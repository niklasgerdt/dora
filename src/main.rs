use DORA::{http, Db};

use tracing_subscriber::{fmt, EnvFilter};

#[tokio::main]
async fn main() {
    // Init logging
    let _ = fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .try_init();

    match Db::from_env().await {
        Ok(db) => {
            tracing::info!("DORA: database connection established.");
            if let Err(err) = http::serve(db).await {
                tracing::error!(?err, "server error");
            }
        }
        Err(e) => {
            eprintln!(
                "DORA: no database connection ({}). Set DATABASE_URL to enable DB operations.",
                e
            );
        }
    }
}
