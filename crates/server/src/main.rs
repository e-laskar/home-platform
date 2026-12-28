use adapter_integrations::sandbox::{self, Confinement};
use std::{env, error::Error, path::PathBuf, process::ExitCode};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    if env::args().nth(1).as_deref() == Some("sandbox") {
        let confinement = env::args().nth(2).unwrap_or_default();
        let confinement: Confinement = serde_json::from_str(&confinement)
            .map_err(|error| format!("The integration is not started: {error}"))?;
        let name = confinement
            .program
            .file_name()
            .unwrap_or_default()
            .display()
            .to_string();
        let reason = sandbox::confine_and_run(&confinement);
        return Err(format!("integration {name} is not started: {reason}").into());
    }
    let database = env::var("HOME_PLATFORM_DB").unwrap_or_else(|_| "home-platform.db".into());
    let database = std::path::absolute(database)?;
    if env::args().nth(1).as_deref() == Some("forget-password") {
        server::forget_password(&database)?;
        println!("The home forgot its password: choose a new one in the dashboard");
        return Ok(());
    }
    let address = env::var("HOME_PLATFORM_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let dashboard = env::var("HOME_PLATFORM_WEB").unwrap_or_else(|_| "web/build".into());
    let integrations =
        env::var("HOME_PLATFORM_INTEGRATIONS").unwrap_or_else(|_| "integrations".into());
    let days = env::var("HOME_PLATFORM_HISTORY_DAYS").ok();
    let retention = server::retention_from(days.as_deref())
        .map_err(|invalid| format!("HOME_PLATFORM_HISTORY_DAYS: {invalid}"))?;

    let alerts = server::alerts_from(
        env::var("HOME_PLATFORM_ALERTS").ok().as_deref(),
        env::var("HOME_PLATFORM_ALERTS_TOKEN").ok().as_deref(),
    )
    .map_err(|invalid| format!("HOME_PLATFORM_ALERTS: {invalid}"))?;

    let weather = server::weather_from(env::var("HOME_PLATFORM_WEATHER").ok().as_deref())
        .map_err(|invalid| format!("HOME_PLATFORM_WEATHER: {invalid}"))?;

    let settings = server::Settings {
        alerts,
        weather,
        dashboard: PathBuf::from(dashboard),
        database: database.clone(),
        integrations: std::path::absolute(integrations)?,
        retention,
        backups: server::backups_from(env::var("HOME_PLATFORM_BACKUPS").ok().as_deref()),
        backup_folders: server::folders_from(
            env::var("HOME_PLATFORM_BACKUP_FOLDERS").ok().as_deref(),
        ),
        own_names: server::own_names_from(env::var("HOME_PLATFORM_HOSTS").ok().as_deref()),
        behind_https: server::behind_https_from(env::var("HOME_PLATFORM_HTTPS").ok().as_deref()),
        launch: server::launch_from(
            env::var("HOME_PLATFORM_SANDBOX").ok().as_deref(),
            env::current_exe()?,
        )?,
    };
    if env::args().nth(1).as_deref() == Some("restore") {
        let backup = env::args()
            .nth(2)
            .ok_or("Say which backup to restore: server restore home-2026-12-21.tar.gz")?;
        let restored = server::restore(&settings, std::path::Path::new(&backup))?;
        if let Some(saved) = &restored.saved {
            println!("The home as it was is saved in {}", saved.display());
        }
        for folder in &restored.folders_left {
            println!(
                "The backup holds the folder {folder}, which HOME_PLATFORM_BACKUP_FOLDERS does not list: it is not restored"
            );
        }
        println!("The home is restored from {backup}: start it again");
        return Ok(());
    }
    let started = server::app(&settings)?;
    println!("Keeping the home in {}", database.display());
    println!("Keeping {} days of history", retention.days());
    match &settings.backups {
        Some(folder) => println!("Keeping nightly backups in {}", folder.display()),
        None => {
            println!("No nightly backups: set HOME_PLATFORM_BACKUPS to a folder on a USB drive")
        }
    }
    if started.integrations.is_empty() {
        println!("No integrations in {}", settings.integrations.display());
    }
    for integration in &started.integrations {
        println!("Running the integration {integration}");
    }
    let listener = TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, started.router).await?;
    Ok(())
}
