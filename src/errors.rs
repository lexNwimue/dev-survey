use axum::{
    Json, http::StatusCode, response::{IntoResponse, Response},
};
use serde_json::json;

pub enum ApiError {
    Ok { message: String },
    Created { message: String },
    BadRequest { message: String },
    Unauthorized { message: String },
    Forbidden { message: String },
    NotFound { message: String },
    NotAllowed { message: Option<String> },
    Conflict { message: String },
    UnprocessableEntity { message: String },
    TooManyRequests { message: String },
    InternalServerError { message: String },
    UnsupportedContentType { message: String},
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
       let (status, message) = match self {
            ApiError::Ok { message } => (StatusCode::OK, message),
            ApiError::Created { message } => (StatusCode::CREATED, message),
            ApiError::BadRequest { message } => (StatusCode::BAD_REQUEST, message),
            ApiError::Unauthorized { message } => {
                (StatusCode::UNAUTHORIZED, message)
            }
            ApiError::Forbidden { message } => (StatusCode::FORBIDDEN, message),
            ApiError::NotFound { message } => (StatusCode::NOT_FOUND, message),
            ApiError::Conflict { message } => (StatusCode::CONFLICT, message),
            ApiError::UnprocessableEntity { message } => {
                (StatusCode::UNPROCESSABLE_ENTITY, message)
            }
            ApiError::NotAllowed { message } => (
                StatusCode::METHOD_NOT_ALLOWED,
                message.unwrap_or_else(|| String::from("Method not allowed")),
            )
                ,
            ApiError::TooManyRequests { message } => {
                (StatusCode::TOO_MANY_REQUESTS, message)
            }
            ApiError::InternalServerError { message } => {
                tracing::error!(message);
                (StatusCode::INTERNAL_SERVER_ERROR, String::from("Internal server error while processing your request"))
            },
            ApiError::UnsupportedContentType { message } => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, message)
            }
        };

        (status, Json(json!({"error": message}))).into_response()
    }

        

}

impl From<sea_orm::DbErr> for ApiError {
    fn from(value: sea_orm::DbErr) -> Self {
        ApiError::BadRequest { message: value.to_string() }
    }
}
