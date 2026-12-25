use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::normalization::{
    normalize_playlist_name, normalize_playlist_name_key, utf16_len,
};

pub(crate) const MAX_ACCOUNT_NAME_UTF16: usize = 64;
pub(crate) const MAX_ACCOUNTS_PER_OWNER: i64 = 64;
pub(crate) const MAX_ACCOUNT_HTTP_HEADERS: usize = 32;
pub(crate) const MAX_ACCOUNT_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum AccountPlatform {
    Bilibili,
    Netease,
}

impl AccountPlatform {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Bilibili => "bilibili",
            Self::Netease => "netease",
        }
    }

    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value {
            "bilibili" => Some(Self::Bilibili),
            "netease" => Some(Self::Netease),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceAccountState {
    pub(crate) login: String,
    pub(crate) verification: String,
    pub(crate) connection: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceAccount {
    pub(crate) id: String,
    pub(crate) platform_id: String,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) platform_user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) platform_nickname: Option<String>,
    pub(crate) status: String,
    pub(crate) state: SourceAccountState,
    pub(crate) enabled: bool,
    pub(crate) authentication: String,
    pub(crate) user_agent: String,
    pub(crate) pending: bool,
    pub(crate) created_at_ms: i64,
    pub(crate) updated_at_ms: i64,
}

impl SourceAccount {
    pub(crate) fn can_perform_content_requests(&self) -> bool {
        self.enabled
            && !self.pending
            && self.authentication == "credential"
            && self.state.login == "signed-in"
            && self.status == "ready"
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateAccountInput {
    pub(crate) platform_id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) pending: bool,
}

pub(crate) struct ValidatedNewAccount {
    pub(crate) platform: AccountPlatform,
    pub(crate) name: String,
    pub(crate) name_normalized: String,
    pub(crate) pending: bool,
    pub(crate) user_agent: String,
}

pub(crate) fn validate_new_account(
    input: CreateAccountInput,
) -> Result<ValidatedNewAccount, &'static str> {
    let platform =
        AccountPlatform::from_str(&input.platform_id).ok_or("暂不支持该音乐平台账号。")?;
    let name = normalize_playlist_name(&input.name);
    if name.is_empty() || utf16_len(&name) > MAX_ACCOUNT_NAME_UTF16 {
        return Err("账号名称不能为空且不超过 64 个字符。");
    }
    let name_normalized = normalize_playlist_name_key(&name);
    if name_normalized.is_empty() {
        return Err("账号名称无效。");
    }
    Ok(ValidatedNewAccount {
        platform,
        name,
        name_normalized,
        pending: input.pending,
        user_agent: DEFAULT_USER_AGENT.to_owned(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdateAccountInput {
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) enabled: Option<bool>,
}

pub(crate) struct ValidatedAccountPatch {
    pub(crate) name: Option<(String, String)>,
    pub(crate) enabled: Option<bool>,
}

pub(crate) struct AccountStatusUpdate {
    pub(crate) login_state: String,
    pub(crate) verification_state: String,
    pub(crate) connection_state: String,
    pub(crate) status: String,
    pub(crate) platform_nickname: Option<String>,
}

pub(crate) fn validate_account_patch(
    input: UpdateAccountInput,
) -> Result<ValidatedAccountPatch, &'static str> {
    if input.name.is_none() && input.enabled.is_none() {
        return Err("未提供可更新的账号字段。");
    }
    let name = if let Some(raw) = input.name {
        let normalized = normalize_playlist_name(&raw);
        if normalized.is_empty() || utf16_len(&normalized) > MAX_ACCOUNT_NAME_UTF16 {
            return Err("账号名称不能为空且不超过 64 个字符。");
        }
        let key = normalize_playlist_name_key(&normalized);
        if key.is_empty() {
            return Err("账号名称无效。");
        }
        Some((normalized, key))
    } else {
        None
    };
    Ok(ValidatedAccountPatch {
        name,
        enabled: input.enabled,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct QrSessionInput {
    pub(crate) login_id: String,
}

pub(crate) fn validate_login_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("登录会话标识无效。");
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AccountHttpInput {
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) method: Option<String>,
    #[serde(default)]
    pub(crate) headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub(crate) body: Option<String>,
    #[serde(default)]
    pub(crate) response_type: Option<String>,
    #[serde(default)]
    pub(crate) timeout_ms: Option<u64>,
    #[serde(default)]
    pub(crate) max_response_bytes: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountHttpOutput {
    pub(crate) status: u16,
    pub(crate) status_text: String,
    pub(crate) headers: String,
    pub(crate) body: String,
    pub(crate) is_binary: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateMediaGrantInput {
    pub(crate) account_id: String,
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) headers: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaGrantOutput {
    pub(crate) grant_id: String,
    pub(crate) url: String,
}
