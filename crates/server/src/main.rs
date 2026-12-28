use route_planner::config::Config;
use route_planner::mapfiles::MapFiles;
use route_planner::sites;
use route_planner::traffic::{self, Traffic};
use route_planner::web::{self, App};
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use sqlx::{Connection, MySqlConnection, MySqlPool};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage: route-planner [serve | healthcheck]";

type Failure = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        [] | ["serve"] => serve().await,
        ["healthcheck"] => healthcheck().await,
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Brings the database up to date. One replica at a time; an older program after a rollback accepts a newer
/// database, because migrations only ever add.
async fn prepare(options: &MySqlConnectOptions, config: &Config) -> Result<(), Failure> {
    let mut db = MySqlConnection::connect_with(options).await?;
    let locked: Option<i64> =
        sqlx::query_scalar("SELECT GET_LOCK(CONCAT('route-planner ', DATABASE()), 120)")
            .fetch_one(&mut db)
            .await?;
    if locked != Some(1) {
        return Err("another instance is still changing the database".into());
    }
    sqlx::migrate!()
        .set_ignore_missing(true)
        .run(&mut db)
        .await?;
    sites::prepare(&mut db, &config.public_url).await?;
    db.close().await?;
    Ok(())
}

async fn connect(config: &Config) -> Result<MySqlPool, Failure> {
    let options: MySqlConnectOptions = config.database.parse()?;
    let mut waited = 0;
    loop {
        match prepare(&options, config).await {
            Ok(()) => break,
            // The database may start later than this service.
            Err(e)
                if waited < 60
                    && matches!(e.downcast_ref::<sqlx::Error>(), Some(sqlx::Error::Io(_))) =>
            {
                tracing::info!("waiting for the database: {e}");
                waited += 2;
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(MySqlPoolOptions::new()
        .max_connections(16)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await?)
}

async fn serve() -> Result<(), Failure> {
    let config = Config::from_env()?;
    let db = connect(&config).await?;
    let traffic = Arc::new(Traffic::default());
    let app = App {
        db: db.clone(),
        files: MapFiles::new(config.data_dir.clone()),
        traffic: traffic.clone(),
        config: Arc::new(config),
    };
    tokio::spawn(traffic::save_regularly(db.clone(), traffic.clone()));
    let listener = tokio::net::TcpListener::bind(app.config.listen).await?;
    tracing::info!(
        "listening on {}, public address {}",
        app.config.listen,
        app.config.public_url
    );
    axum::serve(
        listener,
        web::router(app).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    traffic::save(&db, &traffic).await;
    Ok(())
}

async fn shutdown() {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("signals are available");
    tokio::select! {
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

/// For containers without a shell: asks the running service whether it is ready.
async fn healthcheck() -> Result<(), Failure> {
    let config = Config::from_env()?;
    let port = config.listen.port();
    let answer = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()?
        .get(format!("http://127.0.0.1:{port}/ready"))
        .send()
        .await?;
    if answer.status().is_success() {
        Ok(())
    } else {
        Err(format!("not ready: {}", answer.status()).into())
    }
}
