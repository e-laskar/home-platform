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
    // Local only by default: there is no login before step 7.
    let address = env::var("HOME_PLATFORM_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let dashboard = env::var("HOME_PLATFORM_WEB").unwrap_or_else(|_| "web/build".into());
    let database = env::var("HOME_PLATFORM_DB").unwrap_or_else(|_| "home-platform.db".into());
    let integrations =
        env::var("HOME_PLATFORM_INTEGRATIONS").unwrap_or_else(|_| "integrations".into());
    let days = env::var("HOME_PLATFORM_HISTORY_DAYS").ok();
    let retention = server::retention_from(days.as_deref())
        .map_err(|invalid| format!("HOME_PLATFORM_HISTORY_DAYS: {invalid}"))?;

    let database = std::path::absolute(database)?;
    let settings = server::Settings {
        dashboard: PathBuf::from(dashboard),
        database: database.clone(),
        integrations: std::path::absolute(integrations)?,
        retention,
        own_names: server::own_names_from(env::var("HOME_PLATFORM_HOSTS").ok().as_deref()),
    };
    let started = server::app(&settings)?;
    println!("Keeping the home in {}", database.display());
    println!("Keeping {} days of history", retention.days());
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
