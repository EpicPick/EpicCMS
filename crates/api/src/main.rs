//! `epiccms` command line: serve, migrate, worker, create-admin, seed-demo.
use clap::{Parser, Subcommand};
use epiccms_api::config::Config;
use std::io::Read;
use std::sync::Arc;
use tokio::sync::watch;

#[derive(Parser)]
#[command(name = "epiccms", version, about = "EpicCMS — headless visual CMS")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the HTTP server (admin, Management, Delivery, Preview, MCP).
    Serve,
    /// Apply database migrations and exit.
    Migrate,
    /// Run the background worker only (outbox, webhooks).
    Worker,
    /// Create an instance administrator. The password is read from stdin
    /// or from EPICCMS_ADMIN_PASSWORD (never passed as an argument).
    CreateAdmin {
        #[arg(long)]
        email: String,
        #[arg(long, default_value = "Administrator")]
        name: String,
    },
    /// Create isolated demonstration data (two spaces, schemas, pages, users, tokens).
    SeedDemo {
        /// Where to write generated demo credentials (JSON, keep private).
        #[arg(long, default_value = "var/demo-credentials.json")]
        output: String,
    },
}

fn init_tracing(json: bool) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn"));
    if json {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .json()
            .with_current_span(false)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let cfg = Config::from_env()?;
    init_tracing(cfg.log_json);
    match cli.command.unwrap_or(Command::Serve) {
        Command::Migrate => {
            let db = epiccms_persistence::connect(&cfg.database_url, 2).await?;
            epiccms_persistence::migrate(&db).await?;
            tracing::info!("migrations applied");
        }
        Command::CreateAdmin { email, name } => {
            let app = epiccms_api::build_app(&cfg).await?;
            let password = match std::env::var("EPICCMS_ADMIN_PASSWORD") {
                Ok(p) if !p.is_empty() => p,
                _ => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s)?;
                    s.trim_end_matches(['\r', '\n']).to_string()
                }
            };
            let user = epiccms_application::auth::bootstrap_admin(&app, &email, &name, &password)
                .await
                .map_err(epiccms_api::app_error)?;
            println!("administrator created: {} ({})", user.email, user.id);
        }
        Command::SeedDemo { output } => {
            let app = epiccms_api::build_app(&cfg).await?;
            epiccms_api::seed::seed_demo(&app, &output).await?;
        }
        Command::Worker => {
            let app = epiccms_api::build_app(&cfg).await?;
            let (tx, rx) = watch::channel(false);
            let handle = tokio::spawn(epiccms_worker::run(app, Default::default(), rx));
            shutdown_signal().await;
            let _ = tx.send(true);
            let _ = handle.await;
        }
        Command::Serve => {
            let metrics = metrics_exporter_prometheus::PrometheusBuilder::new()
                .install_recorder()
                .ok();
            let app = epiccms_api::build_app(&cfg).await?;
            let (tx, rx) = watch::channel(false);
            let worker = cfg
                .embedded_worker
                .then(|| tokio::spawn(epiccms_worker::run(app.clone(), Default::default(), rx)));
            let cfg = Arc::new(cfg);
            let router = epiccms_api::router(app, cfg.clone(), metrics);
            let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
            tracing::info!(bind = %cfg.bind, public_url = %cfg.public_url, "EpicCMS listening");
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await?;
            let _ = tx.send(true);
            if let Some(w) = worker {
                let _ = w.await;
            }
        }
    }
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown requested");
}
