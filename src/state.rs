use std::sync::Arc;

use crate::env_config::EnvConfig;
use crate::errors::ApiError;
use axum::extract::FromRequest;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use sea_orm::DatabaseConnection;

pub struct AppState {
    pub db: DatabaseConnection,
    pub config: EnvConfig,
}

pub type SharedState = Arc<AppState>;

#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct AppJson<T>(pub T);

impl From<JsonRejection> for ApiError {
    fn from(value: JsonRejection) -> Self {
        match value.status() {
            StatusCode::UNSUPPORTED_MEDIA_TYPE => ApiError::UnsupportedContentType {
                message: String::from("Content Type must be application/json"),
            },
            _ => ApiError::BadRequest {
                message: value.body_text(),
            },
        }
    }
}
