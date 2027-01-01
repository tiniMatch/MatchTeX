use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("连接凭据无效或已过期")]
    Unauthorized,
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    QuotaExceeded(String),
    #[error("内部错误: {0}")]
    Internal(String),
}

impl From<anyhow::Error> for AppError {
    fn from(err: anyhow::Error) -> Self {
        tracing::error!(error = ?err, "internal anyhow error");
        AppError::Internal("服务器内部处理失败，请稍后重试".into())
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        tracing::error!(error = ?err, "io error");
        AppError::Internal("文件读写失败，请稍后重试".into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "success": false,
                    "code": "UNAUTHENTICATED",
                    "msg": "连接凭据无效或已过期",
                })),
            )
                .into_response(),
            AppError::Forbidden(msg) => (
                StatusCode::FORBIDDEN,
                Json(json!({ "success": false, "code": "FORBIDDEN", "msg": msg })),
            )
                .into_response(),
            AppError::NotFound(msg) => (
                StatusCode::NOT_FOUND,
                Json(json!({ "success": false, "code": "NOT_FOUND", "msg": msg })),
            )
                .into_response(),
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "code": "BAD_REQUEST", "msg": msg })),
            )
                .into_response(),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                Json(json!({ "success": false, "code": "CONFLICT", "msg": msg })),
            )
                .into_response(),
            AppError::QuotaExceeded(msg) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "success": false, "code": "QUOTA_EXCEEDED", "msg": msg })),
            )
                .into_response(),
            AppError::Internal(msg) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "code": "INTERNAL_ERROR", "msg": msg })),
            )
                .into_response(),
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;

pub fn ok_json<T: serde::Serialize>(data: T) -> Json<serde_json::Value> {
    Json(json!({
        "success": true,
        "msg": "success",
        "data": data,
    }))
}
