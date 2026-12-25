use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::{ACCOUNT_BODY_LIMIT_BYTES, ACCOUNT_HTTP_BODY_LIMIT_BYTES},
    domain::account::{AccountHttpInput, CreateAccountInput, QrSessionInput, UpdateAccountInput},
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedJson},
    },
};

pub(crate) async fn list_accounts(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let accounts = state.accounts.list_accounts(&actor).await?;
    Ok(Json(json!({ "accounts": accounts })).into_response())
}

pub(crate) async fn create_account(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<CreateAccountInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let account = state.accounts.create_account(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(json!({ "account": account }))).into_response())
}

pub(crate) async fn update_account(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpdateAccountInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let account = state
        .accounts
        .update_account(&actor, &account_id, input)
        .await?;
    Ok(Json(json!({ "account": account })).into_response())
}

pub(crate) async fn delete_account(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    state.accounts.delete_account(&actor, &account_id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(crate) async fn check_account(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let account = state.accounts.check_account(&actor, &account_id).await?;
    Ok(Json(json!({ "account": account })).into_response())
}

pub(crate) async fn start_qr_login(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<QrSessionInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let payload = state
        .accounts
        .start_qr_login(&actor, &account_id, &input.login_id)
        .await?;
    Ok(Json(payload).into_response())
}

pub(crate) async fn poll_qr_login(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<QrSessionInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let payload = state
        .accounts
        .poll_qr_login(&actor, &account_id, &input.login_id)
        .await?;
    Ok(Json(payload).into_response())
}

pub(crate) async fn cancel_qr_login(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<QrSessionInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    state
        .accounts
        .cancel_qr_login(&actor, &account_id, &input.login_id)
        .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(crate) async fn proxy_account_http(
    State(state): State<AppState>,
    Path(account_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<AccountHttpInput, ACCOUNT_HTTP_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let output = state
        .accounts
        .proxy_http(&actor, &account_id, input)
        .await?;
    Ok(Json(output).into_response())
}
