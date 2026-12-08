use std::{env, error::Error, net::SocketAddr};

use corp_travel_api::{ApiConfig, app, app_with_state};
use sqlx::postgres::PgPoolOptions;
use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let filter = match env::var("RUST_LOG") {
        Ok(value) => EnvFilter::try_new(value)?,
        Err(env::VarError::NotPresent) => EnvFilter::new("info"),
        Err(error) => return Err(error.into()),
    };
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let address: SocketAddr = match env::var("API_ADDR") {
        Ok(value) => value.parse()?,
        Err(env::VarError::NotPresent) => "127.0.0.1:8080".parse()?,
        Err(error) => return Err(error.into()),
    };

    let router = match env::var("DATABASE_URL") {
        Ok(database_url) if !database_url.trim().is_empty() => {
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .connect(&database_url)
                .await?;
            tracing::info!("Connected to PostgreSQL");
            let config = ApiConfig::from_env()?;
            app_with_state(pool, config)
        }
        _ => {
            tracing::warn!("DATABASE_URL not set; starting API without database routes");
            app()
        }
    };

    let listener = TcpListener::bind(address).await?;
    tracing::info!(address = %listener.local_addr()?, "API listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = signal::ctrl_c().await {
        tracing::error!(%error, "Failed to listen for shutdown signal");
    }
}
