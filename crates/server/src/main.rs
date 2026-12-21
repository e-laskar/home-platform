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

    let database = std::path::absolute(database)?;
    let app = server::app(&PathBuf::from(dashboard), &database)?;
    println!("Keeping the home in {}", database.display());
    let listener = TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
