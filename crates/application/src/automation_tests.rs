use super::*;
use domain::{
    Action, Automation, AutomationId, Brightness, Command, CommandRequest, Kind, OnOff, Press,
    Trigger,
};
use ports::{AutomationRepository, BoxFuture};
use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::SystemTime,
};

struct Lights {
    sent: Mutex<Vec<(DeviceId, Command)>>,
}

impl DeviceGateway for Lights {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
        self.sent.lock().unwrap().push((device.clone(), command));
        let confirmed = match command {
            _ if device.as_str() == "attic" => Err(NoResponse),
            Command::TurnOn => Ok(on_at(None)),
            Command::TurnOff => Ok(LightValue {
                on_off: OnOff::Off,
                brightness: None,
            }),
            Command::SetBrightness(brightness) => Ok(on_at(Some(brightness))),
        };
        Box::pin(std::future::ready(confirmed))
    }
}

fn on_at(brightness: Option<Brightness>) -> LightValue {
    LightValue {
        on_off: OnOff::On,
        brightness,
    }
}

struct Devices(Mutex<Vec<Device>>);

impl DeviceRepository for Devices {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        Ok(self.all()?.into_iter().find(|device| device.id() == id))
    }
    fn save(&self, device: Device) -> Result<(), StorageFailed> {
        let mut devices = self.0.lock().unwrap();
        let stored = devices.iter_mut().find(|stored| stored.id() == device.id());
        *stored.unwrap() = device;
        Ok(())
    }
}

#[derive(Default)]
struct InMemoryAutomations(Mutex<Vec<(AutomationId, Automation)>>);

impl AutomationRepository for InMemoryAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let id = AutomationId::new(automations.len() as u64 + 1);
        automations.push((id, automation));
        Ok(id)
    }
    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let stored = automations.iter_mut().find(|(stored, _)| *stored == id);
        Ok(stored.map(|(_, stored)| *stored = automation).is_some())
    }
    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let before = automations.len();
        automations.retain(|(stored, _)| *stored != id);
        Ok(automations.len() < before)
    }
}

struct FailingAutomations;

impl AutomationRepository for FailingAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn add(&self, _: Automation) -> Result<AutomationId, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn replace(&self, _: AutomationId, _: Automation) -> Result<bool, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn remove(&self, _: AutomationId) -> Result<bool, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<Event>>);

impl EventPublisher for Recorded {
    fn publish(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH
    }
}

fn devices() -> Vec<Device> {
    let light = |id: &str, name: &str, brightness| {
        let value = LightValue {
            on_off: OnOff::Off,
            brightness,
        };
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::light(DeviceId::new(id), name, State { value, reported_at })
    };
    vec![
        light("attic", "Attic", None),
        Device::button(DeviceId::new("hall-button"), "Hall button", None),
        light("kitchen", "Kitchen", None),
        light("living-room", "Living room", Some(Brightness::FULL)),
    ]
}

struct Fixture {
    home: Home,
    lights: Arc<Lights>,
    events: Arc<Recorded>,
}

fn fixture_with(automations: Arc<dyn AutomationRepository>) -> Fixture {
    let lights = Arc::new(Lights {
        sent: Mutex::default(),
    });
    let events = Arc::new(Recorded::default());
    let home = Home::new(
        lights.clone(),
        Arc::new(Devices(Mutex::new(devices()))),
        automations,
        events.clone(),
        Arc::new(FixedClock),
    );
    Fixture {
        home,
        lights,
        events,
    }
}

fn fixture() -> Fixture {
    fixture_with(Arc::new(InMemoryAutomations::default()))
}

fn when(button: &str, press: Press, light: &str, command: CommandRequest) -> Automation {
    let trigger = Trigger {
        button: DeviceId::new(button),
        press,
    };
    let action = Action {
        device: DeviceId::new(light),
        command,
    };
    Automation::new("Hall light", trigger, action).unwrap()
}

fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fakes should answer immediately"),
    }
}

fn events_of(fixture: &Fixture) -> Vec<Event> {
    fixture.events.0.lock().unwrap().clone()
}

#[test]
fn an_automation_that_can_work_is_stored_and_published() {
    let fixture = fixture();
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );

    let added = fixture.home.add_automation(automation.clone()).unwrap();

    let id = AutomationId::new(1);
    assert_eq!(added, (id, automation.clone()));
    assert_eq!(fixture.home.automations(), Ok(vec![(id, automation)]));
    assert_eq!(events_of(&fixture), [Event::AutomationSaved { id }]);
}

#[test]
fn an_automation_that_cannot_work_is_refused_and_not_stored() {
    let fixture = fixture();
    let dim_to = |percent| CommandRequest::SetBrightness { percent };
    let refused = [
        (
            when(
                "kitchen",
                Press::Short,
                "living-room",
                CommandRequest::TurnOn,
            ),
            "Kitchen is not a button",
        ),
        (
            when("hall-button", Press::Short, "kitchen", dim_to(40)),
            "Kitchen does not support this command",
        ),
        (
            when("hall-button", Press::Short, "living-room", dim_to(150)),
            "Brightness must be between 1% and 100%",
        ),
        (
            when(
                "cellar-button",
                Press::Short,
                "kitchen",
                CommandRequest::TurnOn,
            ),
            "Unknown device cellar-button",
        ),
        (
            when(
                "hall-button",
                Press::Short,
                "cellar",
                CommandRequest::TurnOn,
            ),
            "Unknown device cellar",
        ),
    ];

    for (automation, message) in refused {
        let error = fixture.home.add_automation(automation).unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    let not_a_button = when("kitchen", Press::Short, "kitchen", CommandRequest::TurnOn);
    let expected = Error::NotAButton {
        name: "Kitchen".into(),
    };
    assert_eq!(fixture.home.add_automation(not_a_button), Err(expected));
    assert_eq!(fixture.home.automations(), Ok(vec![]));
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn an_automation_is_changed_only_into_one_that_can_work() {
    let fixture = fixture();
    let first = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let (id, _) = fixture.home.add_automation(first).unwrap();
    let changed = when(
        "hall-button",
        Press::Long,
        "kitchen",
        CommandRequest::TurnOff,
    );

    let saved = fixture.home.change_automation(id, changed.clone());

    assert_eq!(saved, Ok((id, changed.clone())));
    let cannot_work = when("kitchen", Press::Long, "kitchen", CommandRequest::TurnOff);
    let refused = fixture.home.change_automation(id, cannot_work);
    assert!(matches!(refused, Err(Error::NotAButton { .. })));
    assert_eq!(fixture.home.automations(), Ok(vec![(id, changed)]));
    let saved = Event::AutomationSaved { id };
    assert_eq!(events_of(&fixture), [saved.clone(), saved]);
}

#[test]
fn an_unknown_automation_cannot_be_changed_or_removed() {
    let fixture = fixture();
    let unknown = AutomationId::new(9);
    let automation = when(
        "hall-button",
        Press::Long,
        "kitchen",
        CommandRequest::TurnOff,
    );

    let changed = fixture.home.change_automation(unknown, automation);
    let removed = fixture.home.remove_automation(unknown);

    assert_eq!(changed, Err(Error::UnknownAutomation(unknown)));
    assert_eq!(removed, Err(Error::UnknownAutomation(unknown)));
    assert_eq!(
        Error::UnknownAutomation(unknown).to_string(),
        "Unknown automation 9"
    );
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn a_removed_automation_is_gone_and_published() {
    let fixture = fixture();
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let (id, _) = fixture.home.add_automation(automation).unwrap();

    fixture.home.remove_automation(id).unwrap();

    assert_eq!(fixture.home.automations(), Ok(vec![]));
    let expected = [
        Event::AutomationSaved { id },
        Event::AutomationRemoved { id },
    ];
    assert_eq!(events_of(&fixture), expected);
}

#[test]
fn a_press_sends_the_commands_of_its_automations_even_when_one_fails() {
    let fixture = fixture();
    let dim_to_40 = CommandRequest::SetBrightness { percent: 40 };
    for automation in [
        when(
            "hall-button",
            Press::Double,
            "attic",
            CommandRequest::TurnOn,
        ),
        when(
            "hall-button",
            Press::Double,
            "kitchen",
            CommandRequest::TurnOn,
        ),
        when("hall-button", Press::Short, "living-room", dim_to_40),
    ] {
        fixture.home.add_automation(automation).unwrap();
    }

    let failures = run(fixture
        .home
        .run_automations(&DeviceId::new("hall-button"), Press::Double));

    let attic = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [attic]);
    let sent = [
        (DeviceId::new("attic"), Command::TurnOn),
        (DeviceId::new("kitchen"), Command::TurnOn),
    ];
    assert_eq!(*fixture.lights.sent.lock().unwrap(), sent);
    let kitchen = &fixture.home.devices().unwrap()[2];
    let Kind::Light(state) = kitchen.kind() else {
        panic!("the kitchen is a light");
    };
    assert_eq!(state.value, on_at(None));
}

#[test]
fn a_storage_failure_is_reported_instead_of_running_or_saving_automations() {
    let fixture = fixture_with(Arc::new(FailingAutomations));
    let failed = Error::StorageFailed(StorageFailed("disk is full".into()));
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let id = AutomationId::new(1);

    assert_eq!(fixture.home.automations(), Err(failed.clone()));
    let added = fixture.home.add_automation(automation.clone());
    assert_eq!(added, Err(failed.clone()));
    assert_eq!(
        fixture.home.change_automation(id, automation),
        Err(failed.clone())
    );
    assert_eq!(fixture.home.remove_automation(id), Err(failed.clone()));
    let hall = DeviceId::new("hall-button");
    assert_eq!(
        run(fixture.home.run_automations(&hall, Press::Double)),
        [failed]
    );
    assert!(fixture.lights.sent.lock().unwrap().is_empty());
    assert!(events_of(&fixture).is_empty());
}
