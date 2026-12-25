use crate::{
    accounts::session as account_session,
    browser::verification::require_main,
    model::{Account, HttpRequest, classify, validate_public_url},
    state::{AccountSession, RuntimeState},
};
use futures_util::StreamExt;
use std::{sync::Arc, time::Duration};
use tauri::{State, Webview};
use tokio_util::sync::CancellationToken;

mod response;
use response::HttpResponse;

const DOUYIN_IDENTITY_LIMIT: usize = 32 * 1024;
const BILIBILI_SPI_URL: &str = "https://api.bilibili.com/x/frontend/finger/spi";

fn is_bilibili_host(url: &reqwest::Url) -> bool {
    url.host_str()
        .is_some_and(|host| host == "bilibili.com" || host.ends_with(".bilibili.com"))
}

fn is_valid_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b';')
}

fn has_bilibili_buvid(
    cookies: &reqwest_cookie_store::CookieStoreMutex,
    origin: &reqwest::Url,
) -> bool {
    let Ok(guard) = cookies.lock() else {
        return false;
    };
    guard
        .get_request_values(origin)
        .any(|(name, value)| name == "buvid3" && !value.is_empty())
}

async fn ensure_bilibili_buvid_from(
    state: &RuntimeState,
    account: &Account,
    session: &Arc<AccountSession>,
    endpoint: &str,
    cancellation: &CancellationToken,
) -> bool {
    let Ok(origin) = reqwest::Url::parse(endpoint) else {
        return false;
    };
    if has_bilibili_buvid(&session.cookies, &origin) {
        return false;
    }
    let response = match state
        .send_routed(
            account,
            session,
            |client| {
                Ok(client
                    .get(endpoint)
                    .header(reqwest::header::REFERER, "https://www.bilibili.com/"))
            },
            true,
            Duration::from_secs(10),
            cancellation,
        )
        .await
    {
        Ok(resp) if resp.status().is_success() => resp,
        _ => return false,
    };
    let Ok(value) = response.json::<serde_json::Value>().await else {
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
    let domain_attr = if is_bilibili_host(&origin) {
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

/// Check under the browser lifecycle lock before starting and before applying a probe.
fn douyin_probe_account(
    state: &RuntimeState,
    id: &str,
    session: &Arc<AccountSession>,
    cancellation: &CancellationToken,
) -> Result<Account, String> {
    let current = state.account(id)?;
    if !current.enabled
        || session.cancelled.is_cancelled()
        || cancellation.is_cancelled()
        || !state
            .sessions
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|active| Arc::ptr_eq(active, session))
    {
        return Err("operation-cancelled:账号环境已改变。".into());
    }
    if current.pending || account_session::has_pending_login(state, id) {
        return Err("verification-required:此账号正在登录或验证，请先完成当前操作。".into());
    }
    Ok(current)
}

fn douyin_identity_response(user_id: Option<&str>, input: &HttpRequest) -> HttpResponse {
    HttpResponse {
        status: 200,
        status_text: "OK".into(),
        headers: String::new(),
        body: serde_json::json!({"userId":user_id})
            .to_string()
            .into_bytes(),
        is_binary: input.response_type.as_deref() == Some("bytes"),
    }
}

fn apply_douyin_identity(
    state: &RuntimeState,
    input: &HttpRequest,
    session: &Arc<AccountSession>,
    cancellation: &CancellationToken,
    result: Result<String, String>,
) -> Result<HttpResponse, String> {
    let id = input.account_id.as_deref().unwrap();
    let _lifecycle = state.browsers.lock().unwrap();
    let current = douyin_probe_account(state, id, session, cancellation)?;
    let uid = match result {
        Ok(uid) => uid,
        Err(error) => {
            if error.starts_with("verification-required:") {
                state.status(id, "verification-required")?;
            }
            return Err(error);
        }
    };
    // Even guests can receive a valid-looking UID. Never change the binding made at login.
    if current.platform_user_id.as_deref() != Some(uid.as_str())
        || !crate::browser::douyin_browser::projection::has_login(&session.cookies.lock().unwrap())
    {
        state.status(id, "expired")?;
        return Ok(douyin_identity_response(None, input));
    }
    state.save_credentials(id)?;
    account_session::confirm_identity(state, id, &uid)?;
    Ok(douyin_identity_response(Some(&uid), input))
}

pub fn anonymous_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|_| "network-error:无法创建匿名请求。".into())
}
pub fn apply_headers(
    mut request: reqwest::RequestBuilder,
    headers: Option<&std::collections::HashMap<String, String>>,
) -> Result<reqwest::RequestBuilder, String> {
    if let Some(headers) = headers {
        for (key, value) in headers {
            if [
                "cookie",
                "authorization",
                "proxy-authorization",
                "host",
                "set-cookie",
            ]
            .iter()
            .any(|blocked| key.eq_ignore_ascii_case(blocked))
            {
                return Err("invalid-input:请求头不能携带凭证。".into());
            }
            request = request.header(key, value);
        }
    }
    Ok(request)
}

fn response_headers(headers: &reqwest::header::HeaderMap) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for (name, value) in headers {
        if name == reqwest::header::SET_COOKIE {
            continue;
        }
        if !result.is_empty() {
            result.push_str("\r\n");
        }
        // Write directly into the IPC header string, preserving duplicates and iteration order.
        write!(&mut result, "{name}: {}", value.to_str().unwrap_or(""))
            .expect("writing to a String cannot fail");
    }
    result
}

fn require_http_route(url: &reqwest::Url) -> Result<(), String> {
    let douyin = url
        .host_str()
        .is_some_and(|host| host == "douyin.com" || host.ends_with(".douyin.com"));
    if douyin
        && url.path().starts_with("/aweme/v1/web/")
        && url
            .path_segments()
            .is_some_and(|mut segments| segments.any(|part| part == "search"))
    {
        // Search signing and pagination belong to the official page, even if a stale renderer
        // accidentally calls the general HTTP port. Never send or replay its signed search URL.
        return Err("invalid-input:抖音搜索必须通过账号 CDP 页面执行，请重新搜索。".into());
    }
    Ok(())
}

async fn execute(
    state: &RuntimeState,
    input: &HttpRequest,
    cancellation: &CancellationToken,
) -> Result<HttpResponse, String> {
    let url = validate_public_url(&input.url)?;
    if input.credentials.as_deref() != Some("include") {
        require_anonymous_grant(&url, *state.media_port.lock().unwrap())?;
    }
    require_http_route(&url)?;
    let _usage = if input.credentials.as_deref() == Some("include") {
        input
            .account_id
            .as_deref()
            .map(|id| state.use_account(id, "请求数据"))
            .transpose()?
    } else {
        None
    };
    let (session, douyin_probe) = if input.credentials.as_deref() == Some("include") {
        let id = input
            .account_id
            .as_deref()
            .ok_or("account-unavailable:缺少账号请求上下文。")?;
        let account = state.account(id)?;
        if !account.enabled {
            return Err("operation-cancelled:账号已停用。".into());
        }
        if let Some(error) = account.content_error()
            && !crate::accounts::session::is_identity_probe(&account, input, &url)
        {
            return Err(error.into());
        }
        (
            Some(state.session(id)?),
            account_session::is_douyin_probe(&account, input, &url),
        )
    } else {
        (None, false)
    };
    let owned_session = session.clone();
    let _permit = if let Some(session) = &session {
        Some(tokio::select! {
            _ = cancellation.cancelled() => return Err("operation-cancelled:请求已中止。".into()),
            _ = session.cancelled.cancelled() => return Err("operation-cancelled:账号环境已释放。".into()),
            permit = session.queue.acquire() => permit.map_err(|_| "operation-cancelled:账号队列已关闭。")?,
        })
    } else {
        None
    };
    let mut bilibili_default_referer = false;
    if let Some(session) = &session {
        if session.cancelled.is_cancelled() {
            return Err("operation-cancelled:账号环境已更改。".into());
        }
        let id = input.account_id.as_ref().unwrap();
        let current = state.account(id)?;
        if let Some(error) = current.content_error()
            && !crate::accounts::session::is_identity_probe(&current, input, &url)
        {
            return Err(error.into());
        }
        if current.platform_id == "bilibili" && is_bilibili_host(&url) {
            bilibili_default_referer = !input.headers.as_ref().is_some_and(|headers| {
                headers
                    .keys()
                    .any(|key| key.eq_ignore_ascii_case("referer"))
            });
            if ensure_bilibili_buvid_from(state, &current, session, BILIBILI_SPI_URL, cancellation)
                .await
                && current.authentication == "credential"
            {
                let _ = state.save_credentials(id);
            }
        }
        if douyin_probe {
            let _lifecycle = state.browsers.lock().unwrap();
            let current = douyin_probe_account(state, id, session, cancellation)?;
            if current.authentication != "credential" {
                return Ok(douyin_identity_response(None, input));
            }
            if !crate::browser::douyin_browser::projection::has_login(
                &session.cookies.lock().unwrap(),
            ) {
                state.status(id, "expired")?;
                return Ok(douyin_identity_response(None, input));
            }
            if current.platform_user_id.is_none() {
                return Err("invalid-response:抖音账号缺少已确认的用户标识，请重新登录。".into());
            }
        }
        let failures = *session.failures.lock().unwrap();
        let delay = if failures == 0 {
            80
        } else {
            (250_u64 << failures.min(5)).min(8000)
        } + u64::from(rand::random::<u8>());
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let client = match &session {
        Some(session) => session.client.clone(),
        None => anonymous_client()?,
    };
    let method = input
        .method
        .as_deref()
        .unwrap_or("GET")
        .parse::<reqwest::Method>()
        .map_err(|_| "invalid-input:无效请求方法。")?;
    if ![
        reqwest::Method::GET,
        reqwest::Method::POST,
        reqwest::Method::PUT,
        reqwest::Method::PATCH,
        reqwest::Method::DELETE,
    ]
    .contains(&method)
    {
        return Err("invalid-input:不支持的请求方法。".into());
    }
    if let Some(body) = &input.body
        && body.len() > 16 * 1024 * 1024
    {
        return Err("limit-exceeded:请求体超过预算。".into());
    }
    let build = |client: reqwest::Client| {
        let mut request = client.request(method.clone(), url.clone());
        if bilibili_default_referer {
            request = request.header(reqwest::header::REFERER, "https://www.bilibili.com/");
        }
        let mut request = apply_headers(request, input.headers.as_ref())?;
        if let Some(body) = &input.body {
            request = request.body(body.clone());
        }
        Ok(request)
    };
    let work = async {
        let response = if let Some(session) = &session {
            let account = state.account(input.account_id.as_ref().unwrap())?;
            state
                .send_routed(
                    &account,
                    session,
                    build,
                    method == reqwest::Method::GET,
                    Duration::from_millis(input.timeout_ms.unwrap_or(30_000).clamp(100, 120_000)),
                    cancellation,
                )
                .await?
        } else {
            build(client)?
                .send()
                .await
                .map_err(|_| "network-error:无法连接音乐源。".to_string())?
        };
        let status = response.status();
        let final_url = response.url().clone();
        let headers = response_headers(response.headers());
        let limit = input
            .max_response_bytes
            .unwrap_or(16 * 1024 * 1024)
            .min(if douyin_probe {
                DOUYIN_IDENTITY_LIMIT
            } else {
                512 * 1024 * 1024
            });
        let retry_url = if final_url.host_str() == Some("127.0.0.1")
            && final_url.path().starts_with("/media/")
        {
            response
                .headers()
                .get("x-any-music-retry-url")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        } else {
            None
        };
        let over_budget = || {
            format!(
                "response-too-large:{}",
                serde_json::json!({"maxResponseBytes":limit,"finalUrl":retry_url})
            )
        };
        if response.content_length().is_some_and(|v| v > limit as u64) {
            return Err(over_budget());
        }
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| "network-error:媒体读取中断。")?;
            if bytes.len() + chunk.len() > limit {
                return Err(over_budget());
            }
            bytes.extend_from_slice(&chunk);
        }
        if douyin_probe {
            if final_url != url {
                return Err("upstream-error:抖音账号检测请求被重定向。".into());
            }
            let result = account_session::douyin_probe_uid(
                status.as_u16(),
                &String::from_utf8_lossy(&bytes),
            );
            return apply_douyin_identity(
                state,
                input,
                session.as_ref().unwrap(),
                cancellation,
                result,
            );
        }
        if let Some(id) = &input.account_id
            && session.is_some()
        {
            let text = String::from_utf8_lossy(&bytes);
            let account = state.account(id)?;
            let classification = classify(&account.platform_id, status.as_u16(), &text);
            if classification != "ready"
                && !(classification == "expired" && account.authentication == "anonymous")
            {
                state.status(id, classification)?;
                // Identity probes keep the official expired envelope so the portable nav
                // adapter can report not-authenticated instead of wrapping a transport error.
                if classification != "expired"
                    || !crate::accounts::session::is_identity_probe(&account, input, &url)
                {
                    return Err(format!(
                        "{classification}:账号需要登录或验证，请完成后重试。"
                    ));
                }
            }
            if account.authentication == "credential" {
                state.save_credentials(id)?;
            }
            if crate::accounts::session::is_identity_probe(&account, input, &url)
                && final_url == url
                && let Some(next) =
                    crate::accounts::session::identity_status(&account, status.as_u16(), &text)
            {
                if next == "ready" {
                    let value: serde_json::Value =
                        serde_json::from_str(&text).map_err(|_| "账号身份响应无效。")?;
                    let user = if account.platform_id == "netease" {
                        crate::accounts::netease_login::identity(&value)
                            .ok_or("平台未返回有效用户身份。")?
                    } else {
                        value["data"]["mid"]
                            .as_u64()
                            .ok_or("平台未返回用户 ID。")?
                            .to_string()
                    };
                    crate::accounts::session::confirm_identity(state, id, &user)?;
                } else if next == "signed-out" {
                    state.mutate(|snapshot| {
                        let account = snapshot
                            .accounts
                            .iter_mut()
                            .find(|account| account.id == *id)
                            .ok_or("账号不存在。")?;
                        account.set_status("signed-out");
                        // Anonymous browsing remains permitted, independently of the observed login fact.
                        account.resume_after_login();
                        Ok(())
                    })?;
                } else {
                    state.status(id, next)?;
                }
            }
            if final_url.host_str() != validate_public_url(&input.url)?.host_str()
                && final_url.path().contains("login")
            {
                state.status(id, "expired")?;
                return Err("not-authenticated:请求被重定向到登录页面。".into());
            }
        }
        Ok(HttpResponse {
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or("").into(),
            headers,
            body: bytes,
            is_binary: input.response_type.as_deref() == Some("bytes"),
        })
    };
    let expiry = session
        .as_ref()
        .map(|s| s.cancelled.clone())
        .unwrap_or_default();
    let result = tokio::select! {
        _ = cancellation.cancelled() => Err("operation-cancelled:请求已中止。".into()),
        _ = expiry.cancelled() => Err("operation-cancelled:账号环境已释放。".into()),
        result = tokio::time::timeout(Duration::from_millis(input.timeout_ms.unwrap_or(30_000).clamp(100,120_000)), work) => result.unwrap_or_else(|_|Err("request-timeout:请求超时。".into())),
    };
    if let Some(session) = owned_session {
        let mut count = session.failures.lock().unwrap();
        match &result {
            Ok(_) => {
                *count = 0;
            }
            Err(error)
                if error.starts_with("network-error:") || error.starts_with("request-timeout:") =>
            {
                *count += 1;
                // Connection failures do not establish an authentication challenge.
            }
            _ => {}
        }
    }
    result
}

fn require_anonymous_grant(url: &reqwest::Url, media_port: u16) -> Result<(), String> {
    if media_port != 0
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port() == Some(media_port)
        && url.query().is_none()
        && url
            .path()
            .strip_prefix("/media/")
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
    {
        return Ok(());
    }
    Err("unsupported-operation:外置请求需要已验证的原生插件会话；旧清单等待安装授权迁移。".into())
}

#[tauri::command]
pub async fn http_request(
    webview: Webview,
    state: State<'_, RuntimeState>,
    request: HttpRequest,
) -> Result<tauri::ipc::Response, String> {
    require_main(&webview)?;
    request_http(&state, &request).await
}

async fn request_http(
    state: &RuntimeState,
    request: &HttpRequest,
) -> Result<tauri::ipc::Response, String> {
    crate::model::validate_id(&request.request_id)?;
    let cancellation = state.requests.lock().unwrap().begin(&request.request_id)?;
    let budget = Duration::from_millis(request.timeout_ms.unwrap_or(30_000).clamp(100, 120_000));
    let result = tokio::select! {
        _ = cancellation.cancelled() => Err("operation-cancelled:请求已取消。".into()),
        result = tokio::time::timeout(budget, execute(state,request,&cancellation)) => result.unwrap_or_else(|_| Err("request-timeout:请求总预算已用尽。".into())),
    };
    state.requests.lock().unwrap().finish(&request.request_id);
    result?.into_ipc()
}
#[tauri::command]
pub fn cancel_request(
    webview: Webview,
    state: State<'_, RuntimeState>,
    request_id: String,
) -> Result<(), String> {
    require_main(&webview)?;
    crate::model::validate_id(&request_id)?;
    state.requests.lock().unwrap().cancel(&request_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::ipc::{InvokeResponseBody, IpcResponse};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn read_headers(socket: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            let mut chunk = [0; 1024];
            let count = socket.read(&mut chunk).await.unwrap();
            assert!(count > 0 && bytes.len() < 8192);
            bytes.extend_from_slice(&chunk[..count]);
        }
        String::from_utf8(bytes).unwrap().to_ascii_lowercase()
    }

    fn test_request(url: String) -> HttpRequest {
        serde_json::from_value(serde_json::json!({
            "requestId": uuid::Uuid::new_v4().to_string(), "url": url,
            "credentials": "omit", "responseType": "bytes",
            "timeoutMs": 2000, "maxResponseBytes": 4
        }))
        .unwrap()
    }

    fn raw(response: tauri::ipc::Response) -> (serde_json::Value, Vec<u8>) {
        let InvokeResponseBody::Raw(bytes) = response.body().unwrap() else {
            panic!("HTTP response is not raw IPC");
        };
        let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        (
            serde_json::from_slice(&bytes[4..4 + length]).unwrap(),
            bytes[4 + length..].to_vec(),
        )
    }

    fn assert_finished(state: &RuntimeState, request: &HttpRequest) {
        let mut requests = state.requests.lock().unwrap();
        assert!(!requests.begin(&request.request_id).unwrap().is_cancelled());
        requests.finish(&request.request_id);
    }

    #[tokio::test]
    async fn douyin_identity_needs_the_bound_uid_and_keeps_content_verification() {
        let directory =
            std::env::temp_dir().join(format!("http-douyin-probe-{}", uuid::Uuid::new_v4()));
        let mut state = RuntimeState::new(directory.clone()).unwrap();
        state.credential_key_loader = Some(Arc::new(|| Ok([0x5a; 32])));
        let account = crate::state::add_test_account(&state, "douyin");
        let id = account.id;
        account_session::confirm_identity(&state, &id, "123").unwrap();
        let mut request = test_request(account_session::DOUYIN_IDENTITY_URL.into());
        request.account_id = Some(id.clone());
        request.credentials = Some("include".into());
        let (_, body) = raw(request_http(&state, &request).await.unwrap());
        assert_eq!(body, br#"{"userId":null}"#);
        assert_eq!(state.account(&id).unwrap().status, "expired");
        assert_finished(&state, &request);

        let session = state.session(&id).unwrap();
        session
            .cookies
            .lock()
            .unwrap()
            .parse(
                "sessionid=synthetic; Path=/; Secure; HttpOnly",
                &request.url.parse().unwrap(),
            )
            .unwrap();
        let cancel = CancellationToken::new();
        state.status(&id, "verification-required").unwrap();
        let apply = |result| apply_douyin_identity(&state, &request, &session, &cancel, result);
        assert_eq!(
            apply(Ok("123".into())).unwrap().body,
            br#"{"userId":"123"}"#
        );
        assert_eq!(state.account(&id).unwrap().status, "verification-required");
        assert!(apply(Err("upstream-error:fixture".into())).is_err());
        assert_eq!(state.account(&id).unwrap().status, "verification-required");
        assert_eq!(apply(Ok("456".into())).unwrap().body, br#"{"userId":null}"#);
        assert_eq!(state.account(&id).unwrap().status, "expired");
        assert_eq!(
            state.account(&id).unwrap().platform_user_id.as_deref(),
            Some("123")
        );

        cancel.cancel();
        assert!(
            apply(Ok("123".into()))
                .err()
                .unwrap()
                .starts_with("operation-cancelled:")
        );
        assert_eq!(state.account(&id).unwrap().status, "expired");
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn native_read_keeps_account_cookies_range_and_binary_response() {
        for response_type in ["bytes", "text"] {
            let directory =
                std::env::temp_dir().join(format!("http-binary-{}", uuid::Uuid::new_v4()));
            let mut state = RuntimeState::new(directory.clone()).unwrap();
            // Persist test cookies without consulting the system keychain.
            state.credential_key_loader = Some(Arc::new(|| Ok([0x5a; 32])));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/body", listener.local_addr().unwrap());
            let account = crate::state::add_test_account(&state, "bilibili");
            state
                .session(&account.id)
                .unwrap()
                .cookies
                .lock()
                .unwrap()
                .parse("test=native-only; Path=/", &url.parse().unwrap())
                .unwrap();
            let backend = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_headers(&mut socket).await;
                assert!(request.contains("range: bytes=0-3\r\n"));
                assert!(request.contains("cookie: test=native-only\r\n"));
                socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 0-3/8\r\nSet-Cookie: private=yes\r\nConnection: close\r\n\r\n\x00\xff\x80\x01").await.unwrap();
            });
            let mut request = test_request(url);
            request.response_type = Some(response_type.into());
            request.credentials = Some("include".into());
            request.account_id = Some(account.id);
            request.headers = Some(std::collections::HashMap::from([(
                "Range".into(),
                "bytes=0-3".into(),
            )]));
            let (metadata, body) = raw(request_http(&state, &request).await.unwrap());
            assert_eq!(metadata["status"], 206);
            assert_eq!(metadata["statusText"], "Partial Content");
            assert_eq!(metadata["responseType"], response_type);
            let headers = metadata["headers"].as_str().unwrap();
            assert!(headers.contains("content-range: bytes 0-3/8"));
            assert!(!headers.contains("set-cookie"));
            assert_eq!(body, [0, 255, 128, 1]);
            assert_finished(&state, &request);
            backend.await.unwrap();
            drop(state);
            std::fs::remove_dir_all(directory).unwrap();
        }
    }

    #[tokio::test]
    async fn declared_and_chunked_body_limits_keep_recovery_and_release_requests() {
        for response in [
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nx-any-music-retry-url: http://127.0.0.1:1/media/retry\r\nConnection: close\r\n\r\n12345",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nx-any-music-retry-url: http://127.0.0.1:1/media/retry\r\nConnection: close\r\n\r\n5\r\n12345\r\n0\r\n\r\n",
        ] {
            let directory =
                std::env::temp_dir().join(format!("http-limit-{}", uuid::Uuid::new_v4()));
            let state = RuntimeState::new(directory.clone()).unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            *state.media_port.lock().unwrap() = address.port();
            let backend = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                read_headers(&mut socket).await;
                socket.write_all(response.as_bytes()).await.unwrap();
            });
            let request = test_request(format!("http://{address}/media/{}", uuid::Uuid::new_v4()));
            let error = request_http(&state, &request).await.err().unwrap();
            let details: serde_json::Value =
                serde_json::from_str(error.strip_prefix("response-too-large:").unwrap()).unwrap();
            assert_eq!(details["maxResponseBytes"], 4);
            assert_eq!(details["finalUrl"], "http://127.0.0.1:1/media/retry");
            assert_finished(&state, &request);
            backend.await.unwrap();
            drop(state);
            std::fs::remove_dir_all(directory).unwrap();
        }
    }

    #[tokio::test]
    async fn stalled_native_body_cancellation_and_timeout_release_requests() {
        for cancel in [true, false] {
            let directory =
                std::env::temp_dir().join(format!("http-cancel-{}", uuid::Uuid::new_v4()));
            let state = Arc::new(RuntimeState::new(directory.clone()).unwrap());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            *state.media_port.lock().unwrap() = address.port();
            let (sent, received) = tokio::sync::oneshot::channel();
            let backend = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                read_headers(&mut socket).await;
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
                let _ = sent.send(());
                // Observe the real native read closing its connection, without a product UI.
                let mut buffer = [0; 4096];
                // Dropping a canceled native read may close with FIN or reset the
                // connection on macOS; both prove that the stalled read is gone.
                match socket.read(&mut buffer).await {
                    Ok(0) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
                    result => panic!("Expected the canceled connection to close: {result:?}"),
                }
            });
            let mut request =
                test_request(format!("http://{address}/media/{}", uuid::Uuid::new_v4()));
            if !cancel {
                request.timeout_ms = Some(100);
            }
            let state_for_cancel = state.clone();
            let id = request.request_id.clone();
            let cancel_task = tokio::spawn(async move {
                received.await.unwrap();
                if cancel {
                    state_for_cancel.requests.lock().unwrap().cancel(&id);
                }
            });
            let error =
                tokio::time::timeout(Duration::from_secs(3), request_http(&state, &request))
                    .await
                    .unwrap()
                    .err()
                    .unwrap();
            assert!(error.starts_with(if cancel {
                "operation-cancelled:"
            } else {
                "request-timeout:"
            }));
            assert_finished(&state, &request);
            cancel_task.await.unwrap();
            tokio::time::timeout(Duration::from_secs(3), backend)
                .await
                .unwrap()
                .unwrap();
            drop(state);
            std::fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn unbound_anonymous_requests_cannot_bypass_plugin_authority() {
        for value in [
            "https://example.com/api",
            "http://127.0.0.1:9900/admin",
            "http://127.0.0.1:9901/media/00000000-0000-0000-0000-000000000000",
        ] {
            assert!(require_anonymous_grant(&value.parse().unwrap(), 9900).is_err());
        }
        assert!(
            require_anonymous_grant(
                &"http://127.0.0.1:9900/media/00000000-0000-0000-0000-000000000000"
                    .parse()
                    .unwrap(),
                9900
            )
            .is_ok()
        );
    }
    #[test]
    fn credential_headers_are_rejected_case_insensitively_and_public_headers_are_kept() {
        let client = anonymous_client().unwrap();
        for name in [
            "COOKIE",
            "aUtHoRiZaTiOn",
            "Proxy-Authorization",
            "Host",
            "Set-Cookie",
        ] {
            let headers = std::collections::HashMap::from([(name.to_owned(), "private".into())]);
            assert!(
                apply_headers(client.get("https://example.com/"), Some(&headers))
                    .err()
                    .unwrap()
                    .starts_with("invalid-input:")
            );
        }
        let headers = std::collections::HashMap::from([
            ("Range".into(), "bytes=0-1023".into()),
            ("X-Cookie-Hint".into(), "public".into()),
        ]);
        let request = apply_headers(client.get("https://example.com/"), Some(&headers))
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.headers()["range"], "bytes=0-1023");
        assert_eq!(request.headers()["x-cookie-hint"], "public");
    }

    #[test]
    fn response_header_projection_keeps_duplicates_and_invalid_text_without_credentials() {
        use reqwest::header::{HeaderMap, HeaderValue};
        let mut headers = HeaderMap::new();
        assert_eq!(response_headers(&headers), "");
        headers.append("set-cookie", "sessionid=private".parse().unwrap());
        assert_eq!(response_headers(&headers), "");
        headers.append("content-type", "application/json".parse().unwrap());
        assert_eq!(response_headers(&headers), "content-type: application/json");
        headers.append("x-public", "first".parse().unwrap());
        headers.append("x-public", "second".parse().unwrap());
        headers.append("x-binary", HeaderValue::from_bytes(b"\x80").unwrap());
        let output = response_headers(&headers);
        let mut lines: Vec<_> = output.split("\r\n").collect();
        lines.sort_unstable();
        assert_eq!(
            lines,
            vec![
                "content-type: application/json",
                "x-binary: ",
                "x-public: first",
                "x-public: second"
            ]
        );
        assert!(output.find("x-public: first").unwrap() < output.find("x-public: second").unwrap());
    }

    #[test]
    fn douyin_search_cannot_use_native_http_but_details_and_other_sources_can() {
        for url in [
            "https://www.douyin.com/aweme/v1/web/general/search/stream/?keyword=test",
            "https://www.douyin.com/aweme/v1/web/general/search/single/",
            "https://www-hj.douyin.com/aweme/v1/web/music/search/",
        ] {
            assert!(
                require_http_route(&url.parse().unwrap())
                    .unwrap_err()
                    .starts_with("invalid-input:")
            );
        }
        for url in [
            "https://www.douyin.com/aweme/v1/web/aweme/detail/",
            "https://www.douyin.com/aweme/v1/web/music/detail/",
            "https://www.douyin.com/search/test?type=general",
            "https://api.bilibili.com/x/web-interface/search/type",
            "https://douyin.com.example/aweme/v1/web/general/search/stream/",
        ] {
            assert!(require_http_route(&url.parse().unwrap()).is_ok());
        }
    }

    #[tokio::test]
    async fn bilibili_buvid_bootstrap_populates_cookies_once_via_routed_client() {
        let directory =
            std::env::temp_dir().join(format!("http-bili-buvid-{}", uuid::Uuid::new_v4()));
        let mut state = RuntimeState::new(directory.clone()).unwrap();
        state.credential_key_loader = Some(Arc::new(|| Ok([0x5a; 32])));
        let account = crate::state::add_test_account(&state, "bilibili");
        let session = state.session(&account.id).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!(
            "http://{}/x/frontend/finger/spi",
            listener.local_addr().unwrap()
        );
        let backend = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_headers(&mut socket).await;
            assert!(request.contains("referer: https://www.bilibili.com/\r\n"));
            let body = r#"{"code":0,"data":{"b_3":"NATIVE-B3","b_4":"NATIVE-B4"}}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });

        let cancel = CancellationToken::new();
        assert!(ensure_bilibili_buvid_from(&state, &account, &session, &endpoint, &cancel).await);
        // Second call sees buvid3 already present and does not send another request.
        assert!(!ensure_bilibili_buvid_from(&state, &account, &session, &endpoint, &cancel).await);
        let origin: reqwest::Url = endpoint.parse().unwrap();
        let cookies: Vec<(String, String)> = session
            .cookies
            .lock()
            .unwrap()
            .get_request_values(&origin)
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        assert!(cookies.contains(&("buvid3".into(), "NATIVE-B3".into())));
        assert!(cookies.contains(&("buvid4".into(), "NATIVE-B4".into())));
        backend.await.unwrap();
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
