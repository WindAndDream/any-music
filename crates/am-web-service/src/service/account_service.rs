use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    body::Body,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use reqwest_cookie_store::{CookieStore, CookieStoreMutex};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use crate::{
    auth::Actor,
    crypto::CredentialVault,
    domain::account::{
        AccountHttpInput, AccountHttpOutput, AccountPlatform, AccountStatusUpdate,
        CreateAccountInput, CreateMediaGrantInput, DEFAULT_USER_AGENT, MAX_ACCOUNT_HTTP_HEADERS,
        MAX_ACCOUNT_HTTP_RESPONSE_BYTES, MAX_ACCOUNTS_PER_OWNER, MediaGrantOutput, SourceAccount,
        UpdateAccountInput, validate_account_patch, validate_login_id, validate_new_account,
    },
    error::ServiceError,
    repository::{AccountRepository, RepoError},
};

const NETEASE_QR_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Edg/126.0.0.0";
const MAX_MEDIA_GRANTS_PER_OWNER: usize = 256;
const MEDIA_GRANT_TTL: Duration = Duration::from_secs(4 * 3600);
const QR_SESSION_TTL: Duration = Duration::from_secs(180);

/// Upstream endpoint configuration. Production defaults to official Bilibili & NetEase hosts;
/// integration tests may override with a local mock server URL.
#[derive(Clone)]
pub struct AccountUpstreamConfig {
    pub bilibili_passport_base: String,
    pub bilibili_api_base: String,
    pub netease_base: String,
    pub extra_allowed_host: Option<String>,
}

impl Default for AccountUpstreamConfig {
    fn default() -> Self {
        Self {
            bilibili_passport_base: "https://passport.bilibili.com".into(),
            bilibili_api_base: "https://api.bilibili.com".into(),
            netease_base: "https://music.163.com".into(),
            extra_allowed_host: None,
        }
    }
}

struct AccountSessionEntry {
    cookies: Arc<CookieStoreMutex>,
    client: reqwest::Client,
    queue: Arc<Semaphore>,
    cancelled: CancellationToken,
}

#[derive(Clone)]
struct QrSessionEntry {
    platform: AccountPlatform,
    login_id: String,
    key: String,
    expires: Instant,
    session: Arc<AccountSessionEntry>,
}

#[derive(Clone)]
struct MediaGrantEntry {
    owner_id: String,
    account_id: String,
    url: String,
    headers: HashMap<String, String>,
    expires: Instant,
}

pub(crate) struct AccountService<R> {
    repo: Arc<R>,
    vault: CredentialVault,
    upstream: AccountUpstreamConfig,
    sessions: Mutex<HashMap<(String, String), Arc<AccountSessionEntry>>>,
    qr_sessions: Mutex<HashMap<(String, String), QrSessionEntry>>,
    media_grants: Mutex<HashMap<String, MediaGrantEntry>>,
}

impl<R: AccountRepository> AccountService<R> {
    pub(crate) fn new(
        repo: Arc<R>,
        vault: CredentialVault,
        upstream: AccountUpstreamConfig,
    ) -> Self {
        Self {
            repo,
            vault,
            upstream,
            sessions: Mutex::new(HashMap::new()),
            qr_sessions: Mutex::new(HashMap::new()),
            media_grants: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) async fn list_accounts(
        &self,
        actor: &Actor,
    ) -> Result<Vec<SourceAccount>, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        self.repo
            .list_accounts(actor.local_user_id.clone())
            .await
            .map_err(map_repo_error)
    }

    pub(crate) async fn create_account(
        &self,
        actor: &Actor,
        input: CreateAccountInput,
    ) -> Result<SourceAccount, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated = validate_new_account(input).map_err(ServiceError::Invalid)?;
        self.repo
            .create_account(
                actor.local_user_id.clone(),
                validated,
                MAX_ACCOUNTS_PER_OWNER,
            )
            .await
            .map_err(map_repo_error)
    }

    pub(crate) async fn update_account(
        &self,
        actor: &Actor,
        account_id: &str,
        input: UpdateAccountInput,
    ) -> Result<SourceAccount, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        let validated = validate_account_patch(input).map_err(ServiceError::Invalid)?;
        let disable = validated.enabled == Some(false);
        let updated = self
            .repo
            .update_account(
                actor.local_user_id.clone(),
                account_id.to_owned(),
                validated,
            )
            .await
            .map_err(map_repo_error)?;
        if disable {
            self.revoke_runtime_state(&actor.local_user_id, account_id);
        }
        Ok(updated)
    }

    pub(crate) async fn delete_account(
        &self,
        actor: &Actor,
        account_id: &str,
    ) -> Result<(), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        self.revoke_runtime_state(&actor.local_user_id, account_id);
        self.repo
            .delete_account(actor.local_user_id.clone(), account_id.to_owned())
            .await
            .map_err(map_repo_error)
    }

    pub(crate) async fn start_qr_login(
        &self,
        actor: &Actor,
        account_id: &str,
        login_id: &str,
    ) -> Result<Value, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        validate_login_id(login_id).map_err(ServiceError::Invalid)?;

        let account = self
            .repo
            .get_account(actor.local_user_id.clone(), account_id.to_owned())
            .await
            .map_err(map_repo_error)?;
        if !account.enabled {
            return Err(ServiceError::Invalid("请先启用此账号。"));
        }
        let platform = AccountPlatform::from_str(&account.platform_id)
            .ok_or(ServiceError::Invalid("暂不支持该音乐平台扫码登录。"))?;

        let user_agent = if account.user_agent.trim().is_empty() {
            DEFAULT_USER_AGENT
        } else {
            &account.user_agent
        };
        let session = build_session(CookieStore::default(), user_agent)?;
        let map_key = (actor.local_user_id.clone(), account_id.to_owned());

        {
            let mut qr_map = self
                .qr_sessions
                .lock()
                .map_err(|_| ServiceError::WriteFailed)?;
            if let Some(old) = qr_map.remove(&map_key) {
                old.session.cancelled.cancel();
            }
            qr_map.insert(
                map_key.clone(),
                QrSessionEntry {
                    platform,
                    login_id: login_id.to_owned(),
                    key: String::new(),
                    expires: Instant::now() + QR_SESSION_TTL,
                    session: session.clone(),
                },
            );
        }

        let result = match platform {
            AccountPlatform::Bilibili => self.generate_bilibili_qr(&session).await,
            AccountPlatform::Netease => self.generate_netease_qr(&session).await,
        };

        match result {
            Ok((key, payload)) => {
                let mut qr_map = self
                    .qr_sessions
                    .lock()
                    .map_err(|_| ServiceError::WriteFailed)?;
                let current = qr_map
                    .get_mut(&map_key)
                    .filter(|entry| {
                        entry.login_id == login_id && !entry.session.cancelled.is_cancelled()
                    })
                    .ok_or(ServiceError::Conflict("二维码会话已取消或被替换。"))?;
                current.key = key;
                current.expires = Instant::now() + QR_SESSION_TTL;
                Ok(payload)
            }
            Err(error) => {
                self.cancel_qr_internal(&actor.local_user_id, account_id, login_id);
                Err(error)
            }
        }
    }

    pub(crate) async fn poll_qr_login(
        &self,
        actor: &Actor,
        account_id: &str,
        login_id: &str,
    ) -> Result<Value, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        validate_login_id(login_id).map_err(ServiceError::Invalid)?;

        let map_key = (actor.local_user_id.clone(), account_id.to_owned());
        let entry = {
            let qr_map = self
                .qr_sessions
                .lock()
                .map_err(|_| ServiceError::ReadFailed)?;
            qr_map
                .get(&map_key)
                .filter(|item| {
                    item.login_id == login_id
                        && !item.session.cancelled.is_cancelled()
                        && item.expires > Instant::now()
                        && !item.key.is_empty()
                })
                .cloned()
                .ok_or(ServiceError::Conflict("二维码会话已过期或已取消。"))?
        };

        let _permit = entry
            .session
            .queue
            .acquire()
            .await
            .map_err(|_| ServiceError::Conflict("二维码会话已关闭。"))?;

        let status_payload = match entry.platform {
            AccountPlatform::Bilibili => self.poll_bilibili_qr(&entry.session, &entry.key).await?,
            AccountPlatform::Netease => self.poll_netease_qr(&entry.session, &entry.key).await?,
        };

        let status = status_payload["status"].as_str().unwrap_or("waiting");
        if status == "expired" {
            self.cancel_qr_internal(&actor.local_user_id, account_id, login_id);
            return Ok(status_payload);
        }
        if status != "signed-in" {
            return Ok(status_payload);
        }

        let (platform_user_id, nickname) = match entry.platform {
            AccountPlatform::Bilibili => self.verify_bilibili_login(&entry.session).await?,
            AccountPlatform::Netease => self.verify_netease_login(&entry.session).await?,
        };

        let ciphertext = self.seal_cookie_store(&entry.session.cookies)?;
        let committed = self
            .repo
            .commit_account_login(
                actor.local_user_id.clone(),
                account_id.to_owned(),
                platform_user_id,
                nickname,
                ciphertext,
            )
            .await
            .map_err(map_repo_error)?;

        // Replace live runtime session and drop completed QR session.
        {
            let mut sessions = self
                .sessions
                .lock()
                .map_err(|_| ServiceError::WriteFailed)?;
            if let Some(old) = sessions.insert(map_key.clone(), entry.session.clone()) {
                old.cancelled.cancel();
            }
        }
        {
            let mut qr_map = self
                .qr_sessions
                .lock()
                .map_err(|_| ServiceError::WriteFailed)?;
            if qr_map
                .get(&map_key)
                .is_some_and(|item| item.login_id == login_id)
            {
                qr_map.remove(&map_key);
            }
        }

        Ok(json!({
            "status": "signed-in",
            "account": committed,
        }))
    }

    pub(crate) async fn cancel_qr_login(
        &self,
        actor: &Actor,
        account_id: &str,
        login_id: &str,
    ) -> Result<(), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        validate_login_id(login_id).map_err(ServiceError::Invalid)?;
        self.cancel_qr_internal(&actor.local_user_id, account_id, login_id);
        Ok(())
    }

    pub(crate) async fn check_account(
        &self,
        actor: &Actor,
        account_id: &str,
    ) -> Result<SourceAccount, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        let account = self
            .repo
            .get_account(actor.local_user_id.clone(), account_id.to_owned())
            .await
            .map_err(map_repo_error)?;
        let platform = AccountPlatform::from_str(&account.platform_id)
            .ok_or(ServiceError::Invalid("暂不支持该音乐平台。"))?;

        let raw_creds = self
            .repo
            .load_account_credentials(actor.local_user_id.clone(), account_id.to_owned())
            .await
            .map_err(map_repo_error)?;
        if raw_creds.is_none() {
            return self
                .repo
                .update_account_status(
                    actor.local_user_id.clone(),
                    account_id.to_owned(),
                    AccountStatusUpdate {
                        login_state: "signed-out".into(),
                        verification_state: "not-required".into(),
                        connection_state: "unknown".into(),
                        status: "signed-out".into(),
                        platform_nickname: None,
                    },
                )
                .await
                .map_err(map_repo_error);
        }

        let session = self
            .get_or_load_session(&actor.local_user_id, &account)
            .await?;
        let probe = match platform {
            AccountPlatform::Bilibili => self.probe_bilibili_identity(&session).await,
            AccountPlatform::Netease => self.probe_netease_identity(&session).await,
        };

        match probe {
            Ok(Some((uid, nickname))) => {
                if let Some(expected) = account.platform_user_id.as_deref()
                    && expected != uid
                {
                    return self
                        .repo
                        .update_account_status(
                            actor.local_user_id.clone(),
                            account_id.to_owned(),
                            AccountStatusUpdate {
                                login_state: "signed-out".into(),
                                verification_state: "not-required".into(),
                                connection_state: "available".into(),
                                status: "expired".into(),
                                platform_nickname: None,
                            },
                        )
                        .await
                        .map_err(map_repo_error);
                }
                let ciphertext = self.seal_cookie_store(&session.cookies)?;
                let _ = self
                    .repo
                    .save_account_credentials(
                        actor.local_user_id.clone(),
                        account_id.to_owned(),
                        ciphertext,
                    )
                    .await;
                self.repo
                    .update_account_status(
                        actor.local_user_id.clone(),
                        account_id.to_owned(),
                        AccountStatusUpdate {
                            login_state: "signed-in".into(),
                            verification_state: "not-required".into(),
                            connection_state: "available".into(),
                            status: "ready".into(),
                            platform_nickname: nickname,
                        },
                    )
                    .await
                    .map_err(map_repo_error)
            }
            Ok(None) => self
                .repo
                .update_account_status(
                    actor.local_user_id.clone(),
                    account_id.to_owned(),
                    AccountStatusUpdate {
                        login_state: "signed-out".into(),
                        verification_state: "not-required".into(),
                        connection_state: "available".into(),
                        status: "expired".into(),
                        platform_nickname: None,
                    },
                )
                .await
                .map_err(map_repo_error),
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn proxy_http(
        &self,
        actor: &Actor,
        account_id: &str,
        input: AccountHttpInput,
    ) -> Result<AccountHttpOutput, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(account_id)?;
        let account = self
            .repo
            .get_account(actor.local_user_id.clone(), account_id.to_owned())
            .await
            .map_err(map_repo_error)?;
        let platform = AccountPlatform::from_str(&account.platform_id)
            .ok_or(ServiceError::Invalid("暂不支持该音乐平台。"))?;
        if !account.enabled {
            return Err(ServiceError::Forbidden);
        }

        let target_url = validate_platform_url(
            platform,
            &input.url,
            self.upstream.extra_allowed_host.as_deref(),
        )?;
        let method_str = input
            .method
            .as_deref()
            .unwrap_or("GET")
            .to_ascii_uppercase();
        let method = match method_str.as_str() {
            "GET" => reqwest::Method::GET,
            "POST" => reqwest::Method::POST,
            "HEAD" => reqwest::Method::HEAD,
            _ => return Err(ServiceError::Invalid("仅支持 GET、POST 或 HEAD 请求。")),
        };
        if let Some(headers) = &input.headers
            && headers.len() > MAX_ACCOUNT_HTTP_HEADERS
        {
            return Err(ServiceError::Invalid("请求头数量超过上限。"));
        }

        let session = self
            .get_or_load_session(&actor.local_user_id, &account)
            .await?;
        if platform == AccountPlatform::Bilibili
            && self.ensure_bilibili_buvid(&session).await
            && let Ok(ciphertext) = self.seal_cookie_store(&session.cookies)
        {
            let _ = self
                .repo
                .save_account_credentials(
                    actor.local_user_id.clone(),
                    account_id.to_owned(),
                    ciphertext,
                )
                .await;
        }
        let mut req = session.client.request(method, target_url.clone());
        let has_referer = input.headers.as_ref().is_some_and(|headers| {
            headers
                .keys()
                .any(|key| key.eq_ignore_ascii_case("referer"))
        });
        if platform == AccountPlatform::Bilibili && !has_referer {
            req = req.header(reqwest::header::REFERER, "https://www.bilibili.com/");
        }
        if let Some(headers) = &input.headers {
            req = apply_safe_headers(req, headers)?;
        }
        if let Some(body) = input.body {
            req = req.body(body);
        }

        let timeout_ms = input.timeout_ms.unwrap_or(15_000).clamp(500, 30_000);
        let max_bytes = input
            .max_response_bytes
            .unwrap_or(MAX_ACCOUNT_HTTP_RESPONSE_BYTES)
            .min(MAX_ACCOUNT_HTTP_RESPONSE_BYTES);

        let mut response = tokio::select! {
            _ = session.cancelled.cancelled() => return Err(ServiceError::Conflict("账号会话已中止。")),
            res = tokio::time::timeout(Duration::from_millis(timeout_ms), req.send()) => {
                match res {
                    Ok(Ok(resp)) => resp,
                    Ok(Err(_)) => return Err(ServiceError::ReadFailed),
                    Err(_) => return Err(ServiceError::Timeout),
                }
            }
        };

        let status = response.status();
        let has_set_cookie = response.headers().contains_key(reqwest::header::SET_COOKIE);
        let header_text = format_response_headers(response.headers());

        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| ServiceError::ReadFailed)?
        {
            if bytes.len() + chunk.len() > max_bytes {
                return Err(ServiceError::Limit);
            }
            bytes.extend_from_slice(&chunk);
        }

        if has_set_cookie && let Ok(ciphertext) = self.seal_cookie_store(&session.cookies) {
            let _ = self
                .repo
                .save_account_credentials(
                    actor.local_user_id.clone(),
                    account_id.to_owned(),
                    ciphertext,
                )
                .await;
        }

        let is_binary = input.response_type.as_deref() == Some("bytes");
        let body = if is_binary {
            STANDARD.encode(&bytes)
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };

        Ok(AccountHttpOutput {
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or("").to_owned(),
            headers: header_text,
            body,
            is_binary,
        })
    }

    pub(crate) async fn create_media_grant(
        &self,
        actor: &Actor,
        input: CreateMediaGrantInput,
    ) -> Result<MediaGrantOutput, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(&input.account_id)?;
        let account = self
            .repo
            .get_account(actor.local_user_id.clone(), input.account_id.clone())
            .await
            .map_err(map_repo_error)?;
        if !account.enabled {
            return Err(ServiceError::Forbidden);
        }
        if !account.can_perform_content_requests() {
            return Err(ServiceError::Unauthenticated);
        }
        let platform = AccountPlatform::from_str(&account.platform_id)
            .ok_or(ServiceError::Invalid("暂不支持该音乐平台。"))?;
        let url = validate_platform_url(
            platform,
            &input.url,
            self.upstream.extra_allowed_host.as_deref(),
        )?;
        if input.headers.len() > MAX_ACCOUNT_HTTP_HEADERS {
            return Err(ServiceError::Invalid("媒体请求头数量超过上限。"));
        }
        for key in input.headers.keys() {
            if is_forbidden_request_header(key) {
                return Err(ServiceError::Invalid("媒体请求头不允许覆盖凭证字段。"));
            }
        }

        // Ensure session is warmed up and credentials are readable.
        let _ = self
            .get_or_load_session(&actor.local_user_id, &account)
            .await?;

        let grant_id = Uuid::new_v4().to_string();
        {
            let mut grants = self
                .media_grants
                .lock()
                .map_err(|_| ServiceError::WriteFailed)?;
            let now = Instant::now();
            grants.retain(|_, grant| grant.expires > now);
            let owner_count = grants
                .values()
                .filter(|grant| grant.owner_id == actor.local_user_id)
                .count();
            if owner_count >= MAX_MEDIA_GRANTS_PER_OWNER {
                return Err(ServiceError::Limit);
            }
            grants.insert(
                grant_id.clone(),
                MediaGrantEntry {
                    owner_id: actor.local_user_id.clone(),
                    account_id: account.id,
                    url: url.into(),
                    headers: input.headers,
                    expires: now + MEDIA_GRANT_TTL,
                },
            );
        }

        Ok(MediaGrantOutput {
            url: format!("api/v1/media/{grant_id}"),
            grant_id,
        })
    }

    pub(crate) async fn delete_media_grant(
        &self,
        actor: &Actor,
        grant_id: &str,
    ) -> Result<(), ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_account_id(grant_id)?;
        let mut grants = self
            .media_grants
            .lock()
            .map_err(|_| ServiceError::WriteFailed)?;
        if grants
            .get(grant_id)
            .is_some_and(|grant| grant.owner_id == actor.local_user_id)
        {
            grants.remove(grant_id);
        }
        Ok(())
    }

    pub(crate) async fn serve_media_grant(&self, grant_id: &str, headers: HeaderMap) -> Response {
        let grant = {
            let Ok(grants) = self.media_grants.lock() else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            grants
                .get(grant_id)
                .filter(|entry| entry.expires > Instant::now())
                .cloned()
        };
        let Some(grant) = grant else {
            return StatusCode::NOT_FOUND.into_response();
        };

        let account = match self
            .repo
            .get_account(grant.owner_id.clone(), grant.account_id.clone())
            .await
        {
            Ok(account) if account.can_perform_content_requests() => account,
            _ => return StatusCode::GONE.into_response(),
        };
        let session = match self.get_or_load_session(&grant.owner_id, &account).await {
            Ok(session) => session,
            Err(_) => return StatusCode::BAD_GATEWAY.into_response(),
        };
        if session.cancelled.is_cancelled() {
            return StatusCode::GONE.into_response();
        }

        let mut req = match apply_safe_headers(session.client.get(&grant.url), &grant.headers) {
            Ok(req) => req,
            Err(_) => return StatusCode::BAD_REQUEST.into_response(),
        };
        if let Some(range) = headers.get(axum::http::header::RANGE) {
            req = req.header(reqwest::header::RANGE, range);
        }

        let upstream = tokio::select! {
            biased;
            _ = session.cancelled.cancelled() => return StatusCode::GONE.into_response(),
            res = tokio::time::timeout(Duration::from_secs(30), req.send()) => {
                match res {
                    Ok(Ok(response)) => response,
                    _ => return StatusCode::BAD_GATEWAY.into_response(),
                }
            }
        };

        let mut builder = Response::builder()
            .status(upstream.status().as_u16())
            .header("Cache-Control", "no-store")
            .header("Access-Control-Allow-Origin", "*")
            .header(
                "Access-Control-Expose-Headers",
                "Content-Length, Content-Range, Accept-Ranges, Content-Type",
            )
            .header("Cross-Origin-Resource-Policy", "cross-origin");

        for name in [
            "content-type",
            "content-length",
            "content-range",
            "accept-ranges",
        ] {
            if let Some(value) = upstream.headers().get(name) {
                builder = builder.header(name, value);
            }
        }

        let stream = upstream
            .bytes_stream()
            .take_until(session.cancelled.clone().cancelled_owned());
        builder
            .body(Body::from_stream(stream))
            .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
    }

    async fn get_or_load_session(
        &self,
        owner_id: &str,
        account: &SourceAccount,
    ) -> Result<Arc<AccountSessionEntry>, ServiceError> {
        let key = (owner_id.to_owned(), account.id.clone());
        {
            let sessions = self.sessions.lock().map_err(|_| ServiceError::ReadFailed)?;
            if let Some(existing) = sessions.get(&key)
                && !existing.cancelled.is_cancelled()
            {
                return Ok(existing.clone());
            }
        }

        let encrypted = self
            .repo
            .load_account_credentials(owner_id.to_owned(), account.id.clone())
            .await
            .map_err(map_repo_error)?;
        let store = match encrypted {
            Some(ciphertext) => {
                let bytes = self
                    .vault
                    .open(&ciphertext)
                    .map_err(|_| ServiceError::ReadFailed)?;
                cookie_store::serde::json::load(std::io::Cursor::new(bytes))
                    .map_err(|_| ServiceError::ReadFailed)?
            }
            None => CookieStore::default(),
        };
        let user_agent = if account.user_agent.trim().is_empty() {
            DEFAULT_USER_AGENT
        } else {
            &account.user_agent
        };
        let created = build_session(store, user_agent)?;
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| ServiceError::WriteFailed)?;
        let entry = sessions.entry(key).or_insert_with(|| created.clone());
        if entry.cancelled.is_cancelled() {
            *entry = created.clone();
        }
        Ok(entry.clone())
    }

    fn seal_cookie_store(&self, cookies: &CookieStoreMutex) -> Result<Vec<u8>, ServiceError> {
        let mut bytes = Vec::new();
        {
            let guard = cookies.lock().map_err(|_| ServiceError::WriteFailed)?;
            cookie_store::serde::json::save_incl_expired_and_nonpersistent(&guard, &mut bytes)
                .map_err(|_| ServiceError::WriteFailed)?;
        }
        self.vault
            .seal(&bytes)
            .map_err(|_| ServiceError::WriteFailed)
    }

    fn revoke_runtime_state(&self, owner_id: &str, account_id: &str) {
        let key = (owner_id.to_owned(), account_id.to_owned());
        if let Ok(mut sessions) = self.sessions.lock()
            && let Some(old) = sessions.remove(&key)
        {
            old.cancelled.cancel();
        }
        if let Ok(mut qr) = self.qr_sessions.lock()
            && let Some(old) = qr.remove(&key)
        {
            old.session.cancelled.cancel();
        }
        if let Ok(mut grants) = self.media_grants.lock() {
            grants
                .retain(|_, grant| !(grant.owner_id == owner_id && grant.account_id == account_id));
        }
    }

    fn cancel_qr_internal(&self, owner_id: &str, account_id: &str, login_id: &str) {
        let key = (owner_id.to_owned(), account_id.to_owned());
        if let Ok(mut qr_map) = self.qr_sessions.lock()
            && qr_map
                .get(&key)
                .is_some_and(|entry| entry.login_id == login_id)
            && let Some(removed) = qr_map.remove(&key)
        {
            removed.session.cancelled.cancel();
        }
    }

    async fn generate_bilibili_qr(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<(String, Value), ServiceError> {
        let endpoint = format!(
            "{}/x/passport-login/web/qrcode/generate",
            self.upstream.bilibili_passport_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(20),
            session.client.get(&endpoint).send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        if value["code"] != 0 {
            return Err(ServiceError::ReadFailed);
        }
        let key = value["data"]["qrcode_key"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 128)
            .ok_or(ServiceError::ReadFailed)?;
        let url = value["data"]["url"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 1024)
            .ok_or(ServiceError::ReadFailed)?;
        Ok((
            key.to_owned(),
            json!({ "status": "waiting", "qrContent": url }),
        ))
    }

    async fn poll_bilibili_qr(
        &self,
        session: &AccountSessionEntry,
        key: &str,
    ) -> Result<Value, ServiceError> {
        let endpoint = format!(
            "{}/x/passport-login/web/qrcode/poll",
            self.upstream.bilibili_passport_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(15),
            session
                .client
                .get(&endpoint)
                .query(&[("qrcode_key", key)])
                .send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        if value["code"] != 0 {
            return Err(ServiceError::ReadFailed);
        }
        let status = match value["data"]["code"].as_i64() {
            Some(0) => "signed-in",
            Some(86090) => "scanned",
            Some(86038) => "expired",
            Some(86101) => "waiting",
            _ => return Err(ServiceError::ReadFailed),
        };
        Ok(json!({ "status": status }))
    }

    async fn verify_bilibili_login(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<(String, Option<String>), ServiceError> {
        let identity =
            if let Ok(Some((uid, nickname))) = self.probe_bilibili_identity(session).await {
                (uid, nickname)
            } else {
                // Fallback to DedeUserID cookie verified alongside SESSDATA.
                let (has_sess, dede_uid) = {
                    let guard = session
                        .cookies
                        .lock()
                        .map_err(|_| ServiceError::ReadFailed)?;
                    let mut has_sess = false;
                    let mut uid = None;
                    for cookie in guard.iter_unexpired() {
                        if cookie.name() == "SESSDATA" && !cookie.value().is_empty() {
                            has_sess = true;
                        }
                        if cookie.name() == "DedeUserID"
                            && !cookie.value().is_empty()
                            && cookie.value().bytes().all(|b| b.is_ascii_digit())
                        {
                            uid = Some(cookie.value().to_owned());
                        }
                    }
                    (has_sess, uid)
                };
                match (has_sess, dede_uid) {
                    (true, Some(uid)) => (uid, None),
                    _ => return Err(ServiceError::Unauthenticated),
                }
            };
        // Bilibili WBI search endpoints require buvid3/buvid4 cookies alongside Referer;
        // QR login only sets passport cookies, so seed buvid before sealing credentials.
        let _ = self.fetch_and_store_bilibili_buvid(session).await;
        Ok(identity)
    }

    fn has_bilibili_buvid(&self, cookies: &CookieStoreMutex) -> bool {
        let Ok(origin) = Url::parse(&self.upstream.bilibili_api_base) else {
            return false;
        };
        let Ok(guard) = cookies.lock() else {
            return false;
        };
        guard
            .get_request_values(&origin)
            .any(|(name, value)| name == "buvid3" && !value.is_empty())
    }

    async fn ensure_bilibili_buvid(&self, session: &AccountSessionEntry) -> bool {
        if self.has_bilibili_buvid(&session.cookies) {
            return false;
        }
        let Ok(_permit) = (tokio::select! {
            _ = session.cancelled.cancelled() => return false,
            permit = session.queue.acquire() => permit,
        }) else {
            return false;
        };
        self.fetch_and_store_bilibili_buvid(session).await
    }

    async fn fetch_and_store_bilibili_buvid(&self, session: &AccountSessionEntry) -> bool {
        if self.has_bilibili_buvid(&session.cookies) {
            return false;
        }
        let Ok(origin) = Url::parse(&self.upstream.bilibili_api_base) else {
            return false;
        };
        let endpoint = format!(
            "{}/x/frontend/finger/spi",
            self.upstream.bilibili_api_base.trim_end_matches('/')
        );
        let resp = tokio::select! {
            _ = session.cancelled.cancelled() => return false,
            res = tokio::time::timeout(
                Duration::from_secs(10),
                session
                    .client
                    .get(&endpoint)
                    .header(reqwest::header::REFERER, "https://www.bilibili.com/")
                    .send(),
            ) => match res {
                Ok(Ok(resp)) if resp.status().is_success() => resp,
                _ => return false,
            }
        };
        let Ok(value) = resp.json::<Value>().await else {
            return false;
        };
        if value["code"] != 0 {
            return false;
        }
        let Some(b_3) = value["data"]["b_3"]
            .as_str()
            .filter(|v| is_valid_cookie_value(v))
        else {
            return false;
        };
        let b_4 = value["data"]["b_4"]
            .as_str()
            .filter(|v| is_valid_cookie_value(v));
        let domain_attr = if origin
            .host_str()
            .is_some_and(|h| h == "bilibili.com" || h.ends_with(".bilibili.com"))
        {
            "; Domain=bilibili.com"
        } else {
            ""
        };
        let Ok(mut guard) = session.cookies.lock() else {
            return false;
        };
        let _ = guard.parse(&format!("buvid3={b_3}{domain_attr}; Path=/"), &origin);
        if let Some(b_4) = b_4 {
            let _ = guard.parse(&format!("buvid4={b_4}{domain_attr}; Path=/"), &origin);
        }
        true
    }

    async fn probe_bilibili_identity(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<Option<(String, Option<String>)>, ServiceError> {
        let endpoint = format!(
            "{}/x/web-interface/nav",
            self.upstream.bilibili_api_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(15),
            session
                .client
                .get(&endpoint)
                .header(reqwest::header::REFERER, "https://www.bilibili.com/")
                .send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        if value["code"] == -101 || value["data"]["isLogin"] == false {
            return Ok(None);
        }
        if value["code"] != 0 || value["data"]["isLogin"] != true {
            return Err(ServiceError::ReadFailed);
        }
        let mid = value["data"]["mid"]
            .as_u64()
            .filter(|id| *id > 0)
            .map(|id| id.to_string())
            .ok_or(ServiceError::ReadFailed)?;
        let uname = value["data"]["uname"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 128)
            .map(str::to_owned);
        Ok(Some((mid, uname)))
    }

    async fn generate_netease_qr(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<(String, Value), ServiceError> {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        {
            let mut guard = session
                .cookies
                .lock()
                .map_err(|_| ServiceError::WriteFailed)?;
            let origin =
                Url::parse(&self.upstream.netease_base).map_err(|_| ServiceError::ReadFailed)?;
            let visitor: u128 = rand::random();
            let visitor = format!("{visitor:032x}");
            for (name, value) in [
                ("_ntes_nuid", visitor.clone()),
                ("_ntes_nnid", format!("{visitor},{now_ms}")),
                ("os", "pc".into()),
                (
                    "osver",
                    "Microsoft-Windows-10-Professional-build-19045-64bit".into(),
                ),
                ("appver", "3.0.18.203152".into()),
            ] {
                let _ = guard.parse(&format!("{name}={value}; Path=/"), &origin);
            }
        }
        let endpoint = format!(
            "{}/api/login/qrcode/unikey",
            self.upstream.netease_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(15),
            session
                .client
                .post(&endpoint)
                .header(reqwest::header::USER_AGENT, NETEASE_QR_USER_AGENT)
                .header(reqwest::header::REFERER, "https://music.163.com/")
                .header(reqwest::header::ORIGIN, "https://music.163.com")
                .form(&[("type", "1")])
                .send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        if value["code"] != 200 {
            return Err(ServiceError::ReadFailed);
        }
        let key = value["unikey"]
            .as_str()
            .or_else(|| value["data"]["unikey"].as_str())
            .filter(|k| {
                !k.is_empty()
                    && k.len() <= 256
                    && k.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
            .ok_or(ServiceError::ReadFailed)?;
        let mut qr_url = Url::parse("https://music.163.com/login").expect("valid netease url");
        qr_url.query_pairs_mut().append_pair("codekey", key);
        Ok((
            key.to_owned(),
            json!({ "status": "waiting", "qrContent": qr_url.as_str() }),
        ))
    }

    async fn poll_netease_qr(
        &self,
        session: &AccountSessionEntry,
        key: &str,
    ) -> Result<Value, ServiceError> {
        let endpoint = format!(
            "{}/api/login/qrcode/client/login",
            self.upstream.netease_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(15),
            session
                .client
                .post(&endpoint)
                .header(reqwest::header::USER_AGENT, NETEASE_QR_USER_AGENT)
                .header(reqwest::header::REFERER, "https://music.163.com/")
                .header(reqwest::header::ORIGIN, "https://music.163.com")
                .form(&[("key", key), ("type", "1")])
                .send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        let status = match value["code"].as_i64() {
            Some(800) => "expired",
            Some(801) => "waiting",
            Some(802) => "scanned",
            Some(803) => "signed-in",
            _ => return Err(ServiceError::ReadFailed),
        };
        if status == "signed-in"
            && let Some(cookie_text) = value["cookie"].as_str()
            && let Ok(origin) = Url::parse(&self.upstream.netease_base)
            && let Ok(mut guard) = session.cookies.lock()
        {
            for pair in cookie_text.split(';') {
                if let Some(token) = pair.trim().strip_prefix("MUSIC_U=")
                    && !token.is_empty()
                {
                    let _ = guard.parse(&format!("MUSIC_U={token}; Path=/; HttpOnly"), &origin);
                    break;
                }
            }
        }
        Ok(json!({ "status": status }))
    }

    async fn verify_netease_login(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<(String, Option<String>), ServiceError> {
        self.probe_netease_identity(session)
            .await?
            .ok_or(ServiceError::Unauthenticated)
    }

    async fn probe_netease_identity(
        &self,
        session: &AccountSessionEntry,
    ) -> Result<Option<(String, Option<String>)>, ServiceError> {
        let endpoint = format!(
            "{}/api/w/nuser/account/get",
            self.upstream.netease_base.trim_end_matches('/')
        );
        let value: Value = tokio::time::timeout(
            Duration::from_secs(15),
            session
                .client
                .get(&endpoint)
                .header(reqwest::header::REFERER, "https://music.163.com/")
                .send(),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::ReadFailed)?
        .json()
        .await
        .map_err(|_| ServiceError::ReadFailed)?;

        if value["code"] != 200 {
            return Ok(None);
        }
        let Some(uid) = value["profile"]["userId"].as_u64().filter(|id| *id > 0) else {
            return Ok(None);
        };
        if value["account"]["id"].as_u64() != Some(uid) {
            return Ok(None);
        }
        let nickname = value["profile"]["nickname"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 128)
            .map(str::to_owned);
        Ok(Some((uid.to_string(), nickname)))
    }
}

fn build_session(
    store: CookieStore,
    user_agent: &str,
) -> Result<Arc<AccountSessionEntry>, ServiceError> {
    let cookies = Arc::new(CookieStoreMutex::new(store));
    let client = reqwest::Client::builder()
        .cookie_provider(cookies.clone())
        .user_agent(user_agent)
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|_| ServiceError::ReadFailed)?;
    Ok(Arc::new(AccountSessionEntry {
        cookies,
        client,
        queue: Arc::new(Semaphore::new(1)),
        cancelled: CancellationToken::new(),
    }))
}

fn is_valid_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b';')
}

fn validate_account_id(id: &str) -> Result<(), ServiceError> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(ServiceError::Invalid("账号或媒体标识无效。"));
    }
    Ok(())
}

fn is_forbidden_request_header(name: &str) -> bool {
    [
        "cookie",
        "authorization",
        "proxy-authorization",
        "host",
        "set-cookie",
    ]
    .iter()
    .any(|blocked| name.eq_ignore_ascii_case(blocked))
}

fn apply_safe_headers(
    mut request: reqwest::RequestBuilder,
    headers: &HashMap<String, String>,
) -> Result<reqwest::RequestBuilder, ServiceError> {
    for (key, value) in headers {
        if is_forbidden_request_header(key) {
            return Err(ServiceError::Invalid("请求头不允许携带凭证字段。"));
        }
        request = request.header(key, value);
    }
    Ok(request)
}

fn format_response_headers(headers: &reqwest::header::HeaderMap) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (name, value) in headers {
        if name.as_str().eq_ignore_ascii_case("set-cookie") {
            continue;
        }
        if let Ok(text) = value.to_str() {
            let _ = write!(&mut out, "{name}: {text}\r\n");
        }
    }
    out
}

fn validate_platform_url(
    platform: AccountPlatform,
    raw: &str,
    extra_allowed_host: Option<&str>,
) -> Result<Url, ServiceError> {
    let url = Url::parse(raw).map_err(|_| ServiceError::Invalid("目标请求地址无效。"))?;
    let host = url
        .host_str()
        .ok_or(ServiceError::Invalid("目标地址缺少主机名。"))?
        .to_ascii_lowercase();

    if let Some(extra) = extra_allowed_host
        && (url.scheme() == "http" || url.scheme() == "https")
        && host == extra.to_ascii_lowercase()
    {
        return Ok(url);
    }

    if url.scheme() != "https" && url.scheme() != "http" {
        return Err(ServiceError::Invalid("仅允许 HTTP(S) 平台地址。"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ServiceError::Invalid("目标地址不能包含内嵌凭证。"));
    }

    let allowed = match platform {
        AccountPlatform::Bilibili => {
            host == "api.bilibili.com"
                || host == "passport.bilibili.com"
                || host == "www.bilibili.com"
                || host == "space.bilibili.com"
                || host == "bilivideo.com"
                || host.ends_with(".bilivideo.com")
                || host == "bilivideo.cn"
                || host.ends_with(".bilivideo.cn")
                || host == "hdslb.com"
                || host.ends_with(".hdslb.com")
                || host.ends_with(".akamaized.net")
        }
        AccountPlatform::Netease => {
            host == "music.163.com"
                || host == "interface.music.163.com"
                || host == "interface3.music.163.com"
                || host == "music.126.net"
                || host.ends_with(".music.126.net")
        }
    };
    if !allowed {
        return Err(ServiceError::Forbidden);
    }
    Ok(url)
}

fn map_repo_error(error: RepoError) -> ServiceError {
    match error {
        RepoError::NotFound => ServiceError::NotFound,
        RepoError::DuplicateAccountName => ServiceError::Conflict("同平台下已存在同名账号。"),
        RepoError::DuplicateAccountIdentity => {
            ServiceError::Conflict("该平台账号已绑定其他本地账号条目。")
        }
        RepoError::LimitExceeded => ServiceError::Limit,
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        RepoError::ReadFailed => ServiceError::ReadFailed,
        _ => ServiceError::WriteFailed,
    }
}
