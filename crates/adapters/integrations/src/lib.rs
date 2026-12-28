//! Runs integrations as programs of their own and speaks the integration protocol with them.

mod messages;
pub mod sandbox;

use application::{
    Announcement,
    ports::{BoxFuture, DeviceGateway, NoResponse},
};
use domain::{ButtonName, Command, DeviceId, Level, Press, Reading, Setting};
use messages::{Answer, Incoming, command_json};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command as Process},
    sync::{mpsc, oneshot},
    time::timeout,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    Announced(Announcement),
    State(DeviceId, Setting),
    Pressed(DeviceId, Option<ButtonName>, Press),
    Sensed(DeviceId, Reading),
    Measured(DeviceId, Vec<Level>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub answer: Duration,
    pub restart: Duration,
}

impl Timing {
    pub const DEFAULT: Self = Self {
        answer: Duration::from_secs(5),
        restart: Duration::from_secs(1),
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Sandboxed { launcher: PathBuf },
    Unsandboxed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsimulated {
    UnknownDevice,
    NoResponse,
    Failed(String),
}

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

#[derive(Clone)]
struct Connection {
    to: mpsc::UnboundedSender<String>,
    waiting: Waiting,
}

struct Shared {
    timing: Timing,
    next_id: AtomicU64,
    owners: Mutex<HashMap<DeviceId, usize>>,
    connections: Vec<Mutex<Option<Connection>>>,
}

#[derive(Clone)]
pub struct Integrations {
    names: Arc<Vec<String>>,
    shared: Arc<Shared>,
}

impl Integrations {
    pub fn start(
        folder: &Path,
        data: &Path,
        timing: Timing,
        launch: Launch,
        report: impl Fn(Report) + Send + Sync + 'static,
    ) -> Self {
        let programs = executables_in(folder);
        let names = programs
            .iter()
            .map(|program| program.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let shared = Arc::new(Shared {
            timing,
            next_id: AtomicU64::new(1),
            owners: Mutex::default(),
            connections: programs.iter().map(|_| Mutex::default()).collect(),
        });
        let report = Arc::new(report);
        for (index, program) in programs.into_iter().enumerate() {
            let run = Run {
                index,
                name: names[index].clone(),
                data: data.join(&names[index]),
                launch: launch.clone(),
                shared: shared.clone(),
                report: report.clone(),
            };
            tokio::spawn(run.again_and_again(program));
        }
        Self {
            names: Arc::new(names),
            shared,
        }
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn owns(&self, device: &DeviceId) -> bool {
        lock(&self.shared.owners).contains_key(device)
    }

    pub async fn simulate(&self, device: &DeviceId, action: Value) -> Result<(), Unsimulated> {
        if !self.owns(device) {
            return Err(Unsimulated::UnknownDevice);
        }
        let asked = self
            .ask(device, |id| {
                json!({ "id": id, "type": "simulate", "device": device.as_str(), "action": action })
            })
            .await;
        match asked {
            Some(Answer::Done) => Ok(()),
            Some(Answer::Failed(reason)) => Err(Unsimulated::Failed(reason)),
            Some(Answer::Confirmed(_)) | None => Err(Unsimulated::NoResponse),
        }
    }

    async fn ask(&self, device: &DeviceId, message: impl FnOnce(u64) -> Value) -> Option<Answer> {
        let owner = *lock(&self.shared.owners).get(device)?;
        let connection = lock(&self.shared.connections[owner]).clone()?;
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let (answered, answer) = oneshot::channel();
        lock(&connection.waiting).insert(id, answered);
        let sent = connection.to.send(message(id).to_string());
        let answer = match sent {
            Ok(()) => timeout(self.shared.timing.answer, answer).await.ok()?.ok(),
            Err(_) => None,
        };
        lock(&connection.waiting).remove(&id);
        answer
    }
}

impl DeviceGateway for Integrations {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>> {
        Box::pin(async move {
            let asked = self
                .ask(device, |id| command_json(id, device, command))
                .await;
            match asked {
                Some(Answer::Confirmed(value)) => Ok(value),
                _ => Err(NoResponse),
            }
        })
    }
}

struct Run<R> {
    index: usize,
    name: String,
    data: PathBuf,
    launch: Launch,
    shared: Arc<Shared>,
    report: Arc<R>,
}

impl<R: Fn(Report) + Send + Sync + 'static> Run<R> {
    async fn again_and_again(self, program: PathBuf) {
        loop {
            if let Err(error) = fs::create_dir_all(&self.data) {
                eprintln!("integration {} has no data folder: {error}", self.name);
            }
            let mut process = match self.process(&program) {
                Ok(process) => process,
                Err(reason) => {
                    eprintln!("integration {} is not started: {reason}", self.name);
                    tokio::time::sleep(self.shared.timing.restart).await;
                    continue;
                }
            };
            match process
                .current_dir(&self.data)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(child) => self.talk(child).await,
                Err(error) => eprintln!("integration {} could not start: {error}", self.name),
            }
            tokio::time::sleep(self.shared.timing.restart).await;
        }
    }

    fn process(&self, program: &Path) -> Result<Process, String> {
        match &self.launch {
            Launch::Unsandboxed => Ok(Process::new(program)),
            Launch::Sandboxed { launcher } => {
                let confinement = sandbox::confinement_of(program, &self.data)?;
                let mut process = Process::new(launcher);
                process.arg("sandbox").arg(json!(confinement).to_string());
                Ok(process)
            }
        }
    }

    async fn talk(&self, mut child: Child) {
        let (mut stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (to, mut outgoing) = mpsc::unbounded_channel::<String>();
        let waiting = Waiting::default();
        let connection = Connection {
            to,
            waiting: waiting.clone(),
        };
        *lock(&self.shared.connections[self.index]) = Some(connection);
        let writing = tokio::spawn(async move {
            while let Some(line) = outgoing.recv().await {
                let line = format!("{line}\n");
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            match serde_json::from_str::<Incoming>(&line) {
                Ok(incoming) => self.hear(incoming, &waiting),
                Err(_) => eprintln!(
                    "integration {} said what is not understood: {line}",
                    self.name
                ),
            }
        }
        *lock(&self.shared.connections[self.index]) = None;
        lock(&waiting).clear();
        writing.abort();
        let _ = child.kill().await;
        eprintln!("integration {} stopped, starting it again", self.name);
    }

    fn hear(&self, incoming: Incoming, waiting: &Waiting) {
        match incoming {
            Incoming::Hello(announcements) => {
                for announcement in announcements {
                    self.announce(announcement);
                }
            }
            Incoming::State(device, value) => {
                if self.owns(&device) {
                    (self.report)(Report::State(device, value));
                }
            }
            Incoming::Pressed(device, which, press) => {
                if self.owns(&device) {
                    (self.report)(Report::Pressed(device, which, press));
                }
            }
            Incoming::Sensed(device, reading) => {
                if self.owns(&device) {
                    (self.report)(Report::Sensed(device, reading));
                }
            }
            Incoming::Measured(device, levels) => {
                if self.owns(&device) {
                    (self.report)(Report::Measured(device, levels));
                }
            }
            Incoming::Answer(id, answer) => {
                if let Some(answered) = lock(waiting).remove(&id) {
                    let _ = answered.send(answer);
                }
            }
        }
    }

    fn announce(&self, announcement: Result<Announcement, String>) {
        let announcement = match announcement {
            Ok(announcement) => announcement,
            Err(what) => {
                eprintln!(
                    "integration {} announced what is not understood: {what}",
                    self.name
                );
                return;
            }
        };
        let owner = *lock(&self.shared.owners)
            .entry(announcement.id.clone())
            .or_insert(self.index);
        if owner == self.index {
            (self.report)(Report::Announced(announcement));
        } else {
            eprintln!(
                "integration {} announced {}, which another integration has",
                self.name,
                announcement.id.as_str()
            );
        }
    }

    fn owns(&self, device: &DeviceId) -> bool {
        lock(&self.shared.owners).get(device) == Some(&self.index)
    }
}

fn executables_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut programs: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| std::path::absolute(entry.path()).ok())
        .filter(|path| {
            fs::metadata(path).is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        })
        .collect();
    programs.sort();
    programs
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
