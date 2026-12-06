use crate::{CoreError, CoreResult};
use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AccountKind {
    Offline,
    Microsoft {
        access_token: String,
        refresh_token: String,
        expires_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: AccountKind,
    pub created_at: DateTime<Utc>,
}

impl Account {
    pub fn new_offline(username: impl Into<String>) -> CoreResult<Self> {
        let username = username.into().trim().to_string();
        if username.is_empty() || username.len() > 24 {
            return Err(CoreError::Auth(
                "Tên người chơi Offline phải từ 1 đến 24 ký tự".to_string(),
            ));
        }
        if !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(CoreError::Auth(
                "Tên người chơi chỉ được chứa chữ cái ASCII, chữ số và dấu gạch dưới (_)"
                    .to_string(),
            ));
        }

        let uuid = offline_player_uuid(&username);
        Ok(Self {
            id: Uuid::new_v4().to_string(),
            username,
            uuid,
            kind: AccountKind::Offline,
            created_at: Utc::now(),
        })
    }

    pub fn access_token(&self) -> &str {
        match &self.kind {
            AccountKind::Offline => "0",
            AccountKind::Microsoft { access_token, .. } => access_token.as_str(),
        }
    }

    pub fn user_type(&self) -> &'static str {
        match &self.kind {
            AccountKind::Offline => "legacy",
            AccountKind::Microsoft { .. } => "msa",
        }
    }

    pub fn is_microsoft(&self) -> bool {
        matches!(self.kind, AccountKind::Microsoft { .. })
    }

    pub fn is_expired(&self) -> bool {
        match &self.kind {
            AccountKind::Offline => false,
            AccountKind::Microsoft { expires_at, .. } => {
                Utc::now() + Duration::minutes(5) >= *expires_at
            }
        }
    }
}

/// Computes the exact Mojang OfflinePlayer UUIDv3 (`UUID.nameUUIDFromBytes("OfflinePlayer:<name>")`).
pub fn offline_player_uuid(username: &str) -> String {
    let input = format!("OfflinePlayer:{username}");
    // Standard Java UUID.nameUUIDFromBytes computes MD5 directly over the bytes (no namespace prefix).
    // We use uuid::Builder::from_md5_bytes to match Mojang's exact offline UUID algorithm.
    let digest = md5_compute(input.as_bytes());
    uuid::Builder::from_md5_bytes(digest)
        .into_uuid()
        .hyphenated()
        .to_string()
}

/// Minimal pure-Rust RFC 1321 MD5 implementation used solely for Mojang OfflinePlayer UUIDv3 parity.
fn md5_compute(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let orig_bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&orig_bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountStore {
    pub active_account_id: Option<String>,
    pub accounts: Vec<Account>,
}

impl AccountStore {
    pub fn load(path: &Path) -> CoreResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save(&self, path: &Path) -> CoreResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)?;
        std::fs::write(path, body)?;
        Ok(())
    }

    pub fn active_account(&self) -> Option<&Account> {
        if let Some(id) = &self.active_account_id
            && let Some(acc) = self.accounts.iter().find(|a| &a.id == id)
        {
            return Some(acc);
        }
        self.accounts.first()
    }

    pub fn add_or_update(&mut self, account: Account) {
        if let Some(existing) = self
            .accounts
            .iter_mut()
            .find(|a| a.uuid == account.uuid && a.is_microsoft() == account.is_microsoft())
        {
            *existing = account.clone();
            self.active_account_id = Some(existing.id.clone());
        } else {
            self.active_account_id = Some(account.id.clone());
            self.accounts.push(account);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.accounts.retain(|a| a.id != id);
        if self.active_account_id.as_deref() == Some(id) {
            self.active_account_id = self.accounts.first().map(|a| a.id.clone());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    #[serde(default = "default_interval")]
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Clone)]
pub enum DevicePollStatus {
    Pending,
    SlowDown,
    Completed(Account),
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    expires_in: i64,
}

#[derive(Debug, Deserialize)]
struct MsErrorResponse {
    error: String,
    #[serde(default)]
    error_description: String,
}

#[derive(Debug, Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XblDisplayClaims {
    xui: Vec<XblXui>,
}

#[derive(Debug, Deserialize)]
struct XblXui {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct McLoginResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Debug, Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

/// Encode key-value pairs as `application/x-www-form-urlencoded` without requiring extra reqwest features.
fn encode_form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Start Microsoft OAuth 2.0 Device Code flow (consumer MSA).
pub async fn start_microsoft_device_flow(
    http: &Client,
    client_id: &str,
) -> CoreResult<DeviceCodeResponse> {
    let body = encode_form(&[
        ("client_id", client_id),
        ("scope", "XboxLive.signin offline_access"),
    ]);
    let resp = http
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        return Err(CoreError::Auth(format!(
            "Microsoft Device Code request failed ({status}): {txt}"
        )));
    }
    Ok(resp.json::<DeviceCodeResponse>().await?)
}

/// Poll once for Microsoft Device Code completion; if granted, completes XBL -> XSTS -> Minecraft auth.
pub async fn poll_microsoft_device_flow(
    http: &Client,
    client_id: &str,
    device_code: &str,
) -> CoreResult<DevicePollStatus> {
    let body = encode_form(&[
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ("client_id", client_id),
        ("device_code", device_code),
    ]);
    let resp = http
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let err: MsErrorResponse = resp.json().await.map_err(|e| {
            CoreError::Auth(format!("Không đọc được phản hồi Microsoft OAuth: {e}"))
        })?;
        return match err.error.as_str() {
            "authorization_pending" => Ok(DevicePollStatus::Pending),
            "slow_down" => Ok(DevicePollStatus::SlowDown),
            _ => Err(CoreError::Auth(format!(
                "Đăng nhập Microsoft thất bại ({}): {}",
                err.error, err.error_description
            ))),
        };
    }

    let ms_token: MsTokenResponse = resp.json().await?;
    let account = exchange_ms_token_for_minecraft(http, ms_token).await?;
    Ok(DevicePollStatus::Completed(account))
}

/// Refresh an expired Microsoft Minecraft account using its stored refresh_token.
pub async fn refresh_microsoft_account(
    http: &Client,
    client_id: &str,
    account: &Account,
) -> CoreResult<Account> {
    let refresh_token = match &account.kind {
        AccountKind::Microsoft { refresh_token, .. } => refresh_token.clone(),
        AccountKind::Offline => return Ok(account.clone()),
    };

    let body = encode_form(&[
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", refresh_token.as_str()),
        ("scope", "XboxLive.signin offline_access"),
    ]);
    let resp = http
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let txt = resp.text().await.unwrap_or_default();
        return Err(CoreError::Auth(format!(
            "Làm mới token Microsoft thất bại: {txt}"
        )));
    }
    let mut ms_token: MsTokenResponse = resp.json().await?;
    if ms_token.refresh_token.is_empty() {
        ms_token.refresh_token = refresh_token;
    }
    let mut refreshed = exchange_ms_token_for_minecraft(http, ms_token).await?;
    refreshed.id = account.id.clone();
    refreshed.created_at = account.created_at;
    Ok(refreshed)
}

async fn exchange_ms_token_for_minecraft(
    http: &Client,
    ms_token: MsTokenResponse,
) -> CoreResult<Account> {
    // 1. Xbox Live authenticate
    let xbl_payload = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", ms_token.access_token)
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let xbl_resp = http
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&xbl_payload)
        .send()
        .await?;
    if !xbl_resp.status().is_success() {
        let txt = xbl_resp.text().await.unwrap_or_default();
        return Err(CoreError::Auth(format!("XBL auth thất bại: {txt}")));
    }
    let xbl: XblResponse = xbl_resp.json().await?;
    let user_hash = xbl
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| CoreError::Auth("Thiếu user hash (uhs) từ Xbox Live".to_string()))?;

    // 2. XSTS authorize
    let xsts_payload = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl.token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let xsts_resp = http
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&xsts_payload)
        .send()
        .await?;
    if !xsts_resp.status().is_success() {
        let txt = xsts_resp.text().await.unwrap_or_default();
        if txt.contains("2148916233") {
            return Err(CoreError::Auth(
                "Tài khoản Microsoft này chưa tạo hồ sơ Xbox Live.".to_string(),
            ));
        }
        if txt.contains("2148916238") {
            return Err(CoreError::Auth(
                "Tài khoản trẻ em cần được thêm vào Microsoft Family bởi phụ huynh.".to_string(),
            ));
        }
        return Err(CoreError::Auth(format!("XSTS auth thất bại: {txt}")));
    }
    let xsts: XblResponse = xsts_resp.json().await?;

    // 3. Minecraft Services login_with_xbox
    let mc_login_payload = serde_json::json!({
        "identityToken": format!("XBL3.0 x={user_hash};{}", xsts.token)
    });
    let mc_resp = http
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&mc_login_payload)
        .send()
        .await?;
    if !mc_resp.status().is_success() {
        let txt = mc_resp.text().await.unwrap_or_default();
        return Err(CoreError::Auth(format!(
            "Minecraft Services login thất bại: {txt}"
        )));
    }
    let mc_login: McLoginResponse = mc_resp.json().await?;

    // 4. Fetch Minecraft Profile (verifies ownership)
    let prof_resp = http
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_login.access_token)
        .send()
        .await?;
    if !prof_resp.status().is_success() {
        let txt = prof_resp.text().await.unwrap_or_default();
        return Err(CoreError::Auth(format!(
            "Không tìm thấy hồ sơ Minecraft (tài khoản có thể chưa mua Java Edition): {txt}"
        )));
    }
    let profile: McProfileResponse = prof_resp.json().await?;

    let formatted_uuid = format_dashed_uuid(&profile.id);
    let expires_in = mc_login.expires_in.min(ms_token.expires_in).max(60);

    Ok(Account {
        id: Uuid::new_v4().to_string(),
        username: profile.name,
        uuid: formatted_uuid,
        kind: AccountKind::Microsoft {
            access_token: mc_login.access_token,
            refresh_token: ms_token.refresh_token,
            expires_at: Utc::now() + Duration::seconds(expires_in),
        },
        created_at: Utc::now(),
    })
}

fn format_dashed_uuid(raw: &str) -> String {
    let clean = raw.replace('-', "");
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_mojang_spec() {
        // Known Mojang OfflinePlayer UUID for "Notch":
        // UUID.nameUUIDFromBytes("OfflinePlayer:Notch".getBytes(UTF_8)) == "b50ad385-829d-3141-a216-7e7d7539ba7f"
        assert_eq!(
            offline_player_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
        assert_eq!(
            offline_player_uuid("Steve"),
            "5627dd98-e6be-3c21-b8a8-e92344183641"
        );
    }

    #[test]
    fn offline_account_validation() {
        assert!(Account::new_offline("Player_01").is_ok());
        assert!(Account::new_offline("").is_err());
        assert!(Account::new_offline("bad name!").is_err());
    }
}
