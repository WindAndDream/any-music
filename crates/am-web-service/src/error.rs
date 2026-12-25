use axum::{
    Json,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

pub(crate) enum ServiceError {
    Unauthenticated,
    Forbidden,
    Invalid(&'static str),
    Conflict(&'static str),
    NotFound,
    MethodNotAllowed(&'static str),
    Limit,
    Timeout,
    Busy,
    ReadFailed,
    WriteFailed,
}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        let allow_header = match self {
            Self::MethodNotAllowed(allow) => Some(allow),
            _ => None,
        };
        let (status, code, status_code, category, message, severity, retryable) = match self {
            Self::Unauthenticated => (
                401,
                "not-authenticated",
                "AM-2001",
                "authentication",
                "登录状态已失效，请重新登录后重试。",
                "warning",
                true,
            ),
            Self::Forbidden => (
                403,
                "access-denied",
                "AM-2002",
                "authentication",
                "没有权限访问该内容。",
                "warning",
                false,
            ),
            Self::Invalid(message) => (
                400,
                "invalid-input",
                "AM-1001",
                "common",
                message,
                "warning",
                false,
            ),
            Self::Conflict(message) => (
                409, "conflict", "AM-1003", "common", message, "warning", false,
            ),
            Self::NotFound => (
                404,
                "not-found",
                "AM-1004",
                "common",
                "请求的内容不存在或已失效。",
                "warning",
                false,
            ),
            Self::MethodNotAllowed(_) => (
                405,
                "unsupported-operation",
                "AM-1002",
                "common",
                "当前操作不受支持。",
                "warning",
                false,
            ),
            Self::Limit => (
                409,
                "limit-exceeded",
                "AM-1006",
                "common",
                "已达到允许的数量或大小上限。",
                "warning",
                false,
            ),
            Self::Timeout => (
                408,
                "request-timeout",
                "AM-4003",
                "network",
                "网络请求超时，请稍后重试。",
                "warning",
                true,
            ),
            Self::Busy => (
                503,
                "rate-limited",
                "AM-3004",
                "network",
                "请求过于频繁，请稍后重试。",
                "warning",
                true,
            ),
            Self::ReadFailed => (
                500,
                "storage-read-failed",
                "AM-5001",
                "storage",
                "本地数据读取失败。",
                "error",
                true,
            ),
            Self::WriteFailed => (
                500,
                "storage-write-failed",
                "AM-5002",
                "storage",
                "本地数据保存失败。",
                "error",
                true,
            ),
        };
        let mut response = (
            StatusCode::from_u16(status).expect("service status is an HTTP status"),
            Json(json!({ "error": {
                "code": code,
                "statusCode": status_code,
                "category": category,
                "message": message,
                "severity": severity,
                "isRetryable": retryable,
            } })),
        )
            .into_response();
        if status == 401 {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, "Bearer".parse().unwrap());
        }
        if let Some(allow) = allow_header {
            response
                .headers_mut()
                .insert(header::ALLOW, header::HeaderValue::from_static(allow));
        }
        response
    }
}
