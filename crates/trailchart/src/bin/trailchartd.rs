//! trailchartd: the server half of trailchart.

use std::path::PathBuf;

use clap::Parser;
use trailchart::server::{App, router};
use trailchart::store::Store;

#[derive(Debug, Parser)]
#[command(name = "trailchartd", version, about = "trailchart server")]
struct Args {
    /// SQLite database file.
    #[arg(
        long,
        env = "TT_DB",
        default_value = "/var/lib/trailchart/trailchart.db"
    )]
    db: PathBuf,

    /// Address to listen on. Keep it on loopback and put a TLS proxy in front.
    #[arg(long, env = "TT_BIND", default_value = "127.0.0.1:9180")]
    bind: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "trailchart::server=info,tower_http=warn".into()),
        )
        .init();

    let args = Args::parse();
    let store = Store::open(&args.db)?;
    let listener = tokio::net::TcpListener::bind(&args.bind).await?;
    tracing::info!(db = %args.db.display(), bind = %args.bind, "trailchartd listening");
    axum::serve(listener, router(App::new(store))).await?;
    Ok(())
}
