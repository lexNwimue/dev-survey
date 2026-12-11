use std::sync::Arc;

use dev_survey::{db::config::connect_db, env_config, handlers, state::AppState};
use tracing::Level;

#[tokio::main]
async fn main() {

    tracing_subscriber::fmt().with_max_level(Level::INFO).init();

    tracing::info!("Starting server...🕙");
    dotenvy::dotenv().expect("env file not found");

    let config = env_config::EnvConfig::parse();

    let db = connect_db(&config.database_url)
        .await
        .expect("unable to connect to db");

    let state = Arc::new(AppState { config, db });

    let port = state.config.port;

    let app = handlers::all_routes().with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    axum::serve(listener, app).await.unwrap();
}
