use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};

use crate::{error::ServiceError, http::response_headers};

const MAX_USERSCRIPT_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone)]
struct UserscriptSetupState {
    script_path: Arc<PathBuf>,
}

pub(crate) fn attach_userscript_setup_routes(
    router: Router,
    userscript_path: Option<PathBuf>,
) -> Router {
    let Some(script_path) = userscript_path else {
        return router;
    };
    let setup_routes = Router::new()
        .route(
            "/setup/userscript",
            get(get_userscript_setup_page)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/setup/any-music.user.js",
            get(get_userscript_bundle).fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .with_state(UserscriptSetupState {
            script_path: Arc::new(script_path),
        })
        .layer(middleware::from_fn(response_headers));
    router.merge(setup_routes)
}

async fn get_userscript_setup_page() -> Response {
    let mut response = (StatusCode::OK, USERSCRIPT_SETUP_HTML).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
}

async fn get_userscript_bundle(
    State(state): State<UserscriptSetupState>,
) -> Result<Response, ServiceError> {
    let path = Arc::clone(&state.script_path);
    let bytes = tokio::task::spawn_blocking(move || read_userscript_file(path.as_ref()))
        .await
        .map_err(|_| ServiceError::ReadFailed)??;
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/javascript; charset=utf-8"),
    );
    Ok(response)
}

fn read_userscript_file(path: &Path) -> Result<Vec<u8>, ServiceError> {
    let file = fs::File::open(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => ServiceError::NotFound,
        _ => ServiceError::ReadFailed,
    })?;
    let metadata = file.metadata().map_err(|_| ServiceError::ReadFailed)?;
    if !metadata.is_file() {
        return Err(ServiceError::NotFound);
    }
    if metadata.len() > MAX_USERSCRIPT_BYTES {
        return Err(ServiceError::Limit);
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    let mut limited = file.take(MAX_USERSCRIPT_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|_| ServiceError::ReadFailed)?;
    if (bytes.len() as u64) > MAX_USERSCRIPT_BYTES {
        return Err(ServiceError::Limit);
    }
    Ok(bytes)
}

const USERSCRIPT_SETUP_HTML: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Any Music 油猴脚本安装与更新</title>
  <style>
    :root {
      color-scheme: light dark;
      --bg: #f6f7f9;
      --card: #ffffff;
      --border: #e2e6ee;
      --text: #1a202c;
      --muted: #5a6577;
      --accent: #2563eb;
      --accent-hover: #1d4ed8;
      --ok-bg: #ecfdf5;
      --ok-border: #a7f3d0;
      --ok-text: #065f46;
      --warn-bg: #fffbeb;
      --warn-border: #fde68a;
      --warn-text: #92400e;
      --info-bg: #eff6ff;
      --info-border: #bfdbfe;
      --info-text: #1e40af;
    }
    @media (prefers-color-scheme: dark) {
      :root {
        --bg: #0f141c;
        --card: #161d27;
        --border: #283344;
        --text: #eef2f7;
        --muted: #9aa7ba;
        --accent: #3b82f6;
        --accent-hover: #60a5fa;
        --ok-bg: #062b22;
        --ok-border: #0f5c47;
        --ok-text: #86efac;
        --warn-bg: #2e2208;
        --warn-border: #664d0f;
        --warn-text: #fcd34d;
        --info-bg: #0f2140;
        --info-border: #1e40af;
        --info-text: #93c5fd;
      }
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      min-height: 100vh;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 24px 16px;
      background: var(--bg);
      color: var(--text);
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      line-height: 1.6;
    }
    main {
      width: 100%;
      max-width: 600px;
      background: var(--card);
      border: 1px solid var(--border);
      border-radius: 16px;
      padding: 28px;
      box-shadow: 0 12px 32px rgba(15, 23, 42, 0.08);
    }
    h1 {
      margin: 0 0 8px;
      font-size: 22px;
      line-height: 1.3;
    }
    .subtitle {
      margin: 0 0 20px;
      color: var(--muted);
      font-size: 14px;
    }
    .status {
      padding: 14px 16px;
      border-radius: 12px;
      border: 1px solid var(--info-border);
      background: var(--info-bg);
      color: var(--info-text);
      font-size: 14px;
      margin-bottom: 20px;
    }
    .status[data-tone="ok"] {
      border-color: var(--ok-border);
      background: var(--ok-bg);
      color: var(--ok-text);
    }
    .status[data-tone="warn"] {
      border-color: var(--warn-border);
      background: var(--warn-bg);
      color: var(--warn-text);
    }
    .status strong {
      display: block;
      margin-bottom: 4px;
      font-size: 15px;
    }
    .actions {
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
      margin-bottom: 20px;
    }
    button, .btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 10px 16px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: transparent;
      color: var(--text);
      font-size: 14px;
      font-weight: 500;
      text-decoration: none;
      cursor: pointer;
    }
    button.primary, .btn.primary {
      background: var(--accent);
      border-color: var(--accent);
      color: #ffffff;
    }
    button.primary:hover, .btn.primary:hover {
      background: var(--accent-hover);
      border-color: var(--accent-hover);
    }
    button:hover, .btn:hover {
      border-color: var(--accent);
    }
    .hidden { display: none !important; }
    .meta {
      padding: 14px 16px;
      border-radius: 12px;
      border: 1px solid var(--border);
      font-size: 13px;
      color: var(--muted);
      margin-bottom: 18px;
    }
    .meta-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      flex-wrap: wrap;
    }
    .meta-row + .meta-row {
      margin-top: 8px;
      padding-top: 8px;
      border-top: 1px solid var(--border);
    }
    code {
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 12px;
      color: var(--text);
      word-break: break-all;
    }
    .stores {
      margin-top: 16px;
      padding-top: 16px;
      border-top: 1px solid var(--border);
      font-size: 13px;
      color: var(--muted);
    }
    .stores-links {
      display: flex;
      flex-wrap: wrap;
      gap: 12px;
      margin-top: 8px;
    }
    .stores a {
      color: var(--accent);
      text-decoration: none;
    }
    .stores a:hover {
      text-decoration: underline;
    }
    .tip {
      margin: 12px 0 0;
      font-size: 12px;
      color: var(--muted);
    }
  </style>
</head>
<body>
  <main>
    <h1>Any Music 油猴脚本安装与更新</h1>
    <p class="subtitle">本页面由本地 Any Music 后端提供，用于安全拉起篡改猴（Tampermonkey）安装或覆盖更新脚本。</p>

    <section id="status-box" class="status" data-tone="info" role="status" aria-live="polite">
      <strong id="status-title">正在准备安装引导……</strong>
      <div id="status-desc">即将打开本地脚本地址，并检测当前浏览器是否已安装篡改猴扩展。</div>
    </section>

    <div class="actions">
      <button id="install-btn" class="primary" type="button">安装 / 覆盖更新油猴脚本</button>
      <a id="store-btn" class="btn hidden" href="https://www.tampermonkey.net/" rel="noopener noreferrer">前往安装篡改猴</a>
      <button id="cancel-redirect-btn" class="btn hidden" type="button">取消自动跳转</button>
      <button id="copy-btn" class="btn" type="button">复制脚本地址</button>
    </div>

    <section class="meta" aria-label="本地连接信息">
      <div class="meta-row">
        <span>本地脚本地址</span>
        <code id="script-url"></code>
      </div>
      <div class="meta-row">
        <span>本地后端地址</span>
        <code id="backend-origin"></code>
      </div>
    </section>

    <section class="stores" aria-label="篡改猴扩展商店">
      <div>如尚未安装篡改猴（Tampermonkey），请先为当前浏览器安装扩展，然后回到此页点击上方按钮重试：</div>
      <div class="stores-links">
        <a href="https://chromewebstore.google.com/detail/tampermonkey/dhdgffkkebhmkfjojejmpbldmpobfkfo" rel="noopener noreferrer">Chrome 商店</a>
        <a href="https://microsoftedge.microsoft.com/addons/detail/tampermonkey/iikmkjmpaadaobahmlepeloendndfphd" rel="noopener noreferrer">Edge 加载项</a>
        <a href="https://addons.mozilla.org/firefox/addon/tampermonkey/" rel="noopener noreferrer">Firefox 附加组件</a>
        <a href="https://www.tampermonkey.net/?browser=safari" rel="noopener noreferrer">Safari</a>
        <a href="https://www.tampermonkey.net/?browser=opera" rel="noopener noreferrer">Opera</a>
        <a href="https://www.tampermonkey.net/" rel="noopener noreferrer">Tampermonkey 官网</a>
      </div>
      <p class="tip">提示：如果已安装篡改猴但未自动弹出安装界面，请确认扩展已启用；在较新版本的 Chrome / Edge 中，还需在扩展管理页开启「开发者模式」或「允许用户脚本」。</p>
    </section>
  </main>

  <script>
    (function () {
      const SCRIPT_PATH = "/setup/any-music.user.js";
      const SCRIPT_URL = new URL(SCRIPT_PATH, window.location.origin).href;
      const POLL_INTERVAL_MS = 150;
      const RAW_SCRIPT_GRACE_MS = 700;
      const MAX_DETECT_MS = 4000;
      const REDIRECT_DELAY_MS = 2000;

      const statusBox = document.getElementById("status-box");
      const statusTitle = document.getElementById("status-title");
      const statusDesc = document.getElementById("status-desc");
      const installBtn = document.getElementById("install-btn");
      const storeBtn = document.getElementById("store-btn");
      const cancelRedirectBtn = document.getElementById("cancel-redirect-btn");
      const copyBtn = document.getElementById("copy-btn");
      const scriptUrlEl = document.getElementById("script-url");
      const backendOriginEl = document.getElementById("backend-origin");

      scriptUrlEl.textContent = SCRIPT_URL;
      backendOriginEl.textContent = window.location.origin;

      function detectTampermonkeyStore(ua) {
        const value = String(ua || "");
        if (/Edg\//i.test(value)) {
          return {
            browser: "Microsoft Edge",
            url: "https://microsoftedge.microsoft.com/addons/detail/tampermonkey/iikmkjmpaadaobahmlepeloendndfphd"
          };
        }
        if (/OPR\/|Opera/i.test(value)) {
          return {
            browser: "Opera",
            url: "https://www.tampermonkey.net/?browser=opera"
          };
        }
        if (/Firefox\//i.test(value)) {
          return {
            browser: "Firefox",
            url: "https://addons.mozilla.org/firefox/addon/tampermonkey/"
          };
        }
        if (/Chrome\/|Chromium\/|CriOS\//i.test(value)) {
          return {
            browser: "Chrome",
            url: "https://chromewebstore.google.com/detail/tampermonkey/dhdgffkkebhmkfjojejmpbldmpobfkfo"
          };
        }
        if (/Safari\//i.test(value)) {
          return {
            browser: "Safari",
            url: "https://www.tampermonkey.net/?browser=safari"
          };
        }
        return {
          browser: "当前浏览器",
          url: "https://www.tampermonkey.net/"
        };
      }

      const detectedStore = detectTampermonkeyStore(navigator.userAgent);
      storeBtn.href = detectedStore.url;
      storeBtn.textContent = "前往 " + detectedStore.browser + " 安装篡改猴";

      let pollTimer = null;
      let redirectTimer = null;

      function clearTimers() {
        if (pollTimer !== null) {
          window.clearInterval(pollTimer);
          pollTimer = null;
        }
        if (redirectTimer !== null) {
          window.clearTimeout(redirectTimer);
          redirectTimer = null;
        }
        cancelRedirectBtn.classList.add("hidden");
      }

      function setStatus(tone, title, desc, showStore) {
        statusBox.setAttribute("data-tone", tone);
        statusTitle.textContent = title;
        statusDesc.textContent = desc;
        if (showStore) {
          storeBtn.classList.remove("hidden");
        } else {
          storeBtn.classList.add("hidden");
        }
      }

      function handleMissingExtension() {
        const params = new URLSearchParams(window.location.search);
        const disableRedirect = params.get("noredirect") === "1";
        if (disableRedirect) {
          setStatus(
            "warn",
            "未检测到篡改猴（Tampermonkey）拦截脚本",
            "浏览器直接显示了脚本源码，说明尚未安装或启用篡改猴。请点击下方按钮前往 " + detectedStore.browser + " 扩展商店安装，安装完成后返回本页重试。",
            true
          );
          return;
        }
        setStatus(
          "warn",
          "未检测到篡改猴（Tampermonkey），即将跳转至扩展商店",
          "浏览器直接打开了脚本原文，未触发篡改猴安装页。2 秒后将自动跳转到 " + detectedStore.browser + " 的篡改猴安装页，安装完成后可重新打开本页。",
          true
        );
        cancelRedirectBtn.classList.remove("hidden");
        redirectTimer = window.setTimeout(function () {
          redirectTimer = null;
          cancelRedirectBtn.classList.add("hidden");
          window.location.assign(detectedStore.url);
        }, REDIRECT_DELAY_MS);
      }

      function launchInstall() {
        clearTimers();
        let popup = null;
        try {
          popup = window.open(SCRIPT_URL, "_blank");
        } catch (_error) {
          popup = null;
        }

        if (!popup) {
          setStatus(
            "warn",
            "浏览器拦截了自动打开的安装标签页",
            "请点击上方「安装 / 覆盖更新油猴脚本」按钮，由您手动触发打开以完成篡改猴检测与安装。",
            true
          );
          return;
        }

        setStatus(
          "info",
          "正在检测篡改猴（Tampermonkey）拦截状态……",
          "已打开本地油猴脚本地址，请稍候；如果篡改猴已弹出安装或覆盖确认页，请在对应标签页完成操作。",
          false
        );

        const startedAt = Date.now();
        let rawScriptSeenAt = null;

        pollTimer = window.setInterval(function () {
          if (popup.closed) {
            clearTimers();
            setStatus(
              "ok",
              "已触发篡改猴安装 / 更新流程",
              "脚本标签页已由扩展接管并关闭。请在篡改猴页面点击「安装」或「重新安装 / 覆盖」完成更新。",
              false
            );
            return;
          }

          let pathname = "";
          let readyState = "";
          let bodyText = "";
          try {
            pathname = popup.location.pathname || "";
            readyState = popup.document ? popup.document.readyState : "";
            bodyText =
              popup.document && popup.document.body
                ? String(popup.document.body.textContent || "")
                : "";
          } catch (_crossOriginError) {
            // Same-origin access threw SecurityError: Tampermonkey took over the tab on its extension origin.
            clearTimers();
            setStatus(
              "ok",
              "已检测到篡改猴接管安装页面",
              "请在弹出的篡改猴标签页中点击「安装」或「覆盖更新」。完成后打开任意网页即可使用 Any Music。",
              false
            );
            return;
          }

          if (pathname === SCRIPT_PATH) {
            if (rawScriptSeenAt === null) {
              rawScriptSeenAt = Date.now();
            }
            const elapsedOnScript = Date.now() - rawScriptSeenAt;
            const looksLikeUserscript = bodyText.indexOf("==UserScript==") !== -1;
            if (
              elapsedOnScript >= RAW_SCRIPT_GRACE_MS &&
              (looksLikeUserscript || readyState === "complete")
            ) {
              clearTimers();
              try {
                popup.close();
              } catch (_closeError) {}
              handleMissingExtension();
              return;
            }
          }

          if (Date.now() - startedAt >= MAX_DETECT_MS) {
            clearTimers();
            setStatus(
              "warn",
              "未能自动确认篡改猴安装状态",
              "如果浏览器未弹出篡改猴安装界面，请先确认已安装并启用篡改猴，再点击「安装 / 覆盖更新油猴脚本」重试。",
              true
            );
          }
        }, POLL_INTERVAL_MS);
      }

      installBtn.addEventListener("click", function () {
        launchInstall();
      });

      cancelRedirectBtn.addEventListener("click", function () {
        clearTimers();
        setStatus(
          "warn",
          "已取消自动跳转",
          "您可以点击下方按钮手动前往扩展商店安装篡改猴，或确认扩展已启用后点击「安装 / 覆盖更新油猴脚本」重试。",
          true
        );
      });

      copyBtn.addEventListener("click", function () {
        const done = function () {
          copyBtn.textContent = "已复制脚本地址";
          window.setTimeout(function () {
            copyBtn.textContent = "复制脚本地址";
          }, 1800);
        };
        if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
          navigator.clipboard.writeText(SCRIPT_URL).then(done).catch(function () {
            window.prompt("请复制以下本地脚本地址：", SCRIPT_URL);
          });
        } else {
          window.prompt("请复制以下本地脚本地址：", SCRIPT_URL);
        }
      });

      const params = new URLSearchParams(window.location.search);
      if (params.get("auto") !== "0") {
        launchInstall();
      } else {
        setStatus(
          "info",
          "准备就绪",
          "点击上方「安装 / 覆盖更新油猴脚本」按钮，开始安装或覆盖更新 Any Music 用户脚本。",
          true
        );
      }
    })();
  </script>
</body>
</html>
"#;
