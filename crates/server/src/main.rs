use std::{env, error::Error, path::PathBuf};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // Local only by default: there is no login before step 7.
    let address = env::var("HOME_PLATFORM_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let dashboard = env::var("HOME_PLATFORM_WEB").unwrap_or_else(|_| "web/build".into());

    let listener = TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, server::app(&PathBuf::from(dashboard))).await?;
    Ok(())
}
