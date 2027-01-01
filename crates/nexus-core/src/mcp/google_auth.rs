//! UI-agnostic Google OAuth 2.0 Authorization Code Flow with PKCE (`S256`)
//! over an ephemeral loopback listener (`127.0.0.1:0`) and atomic token lifecycle.
//!
//! Credentials and tokens are persisted strictly in plaintext XDG `auth.json`
//! (`0600` permissions on Unix; no OS Keychain).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use rand::Rng;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::NexusError;
use crate::config::{AuthStore, GoogleOAuthTokens, NexusConfig, ToolPermission};
use crate::domain::mcp::{GoogleAuthStatus, StartGoogleOAuthInput, StartGoogleOAuthResponse};
use crate::redact::redact;
use crate::storage::sqlite::now_unix;

pub const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
pub const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";

/// Refresh tokens automatically when within 5 minutes of expiry.
pub const REFRESH_WINDOW_SECS: i64 = 300;
/// Loopback callback timeout (3 minutes).
pub const DEFAULT_OAUTH_TIMEOUT: Duration = Duration::from_secs(180);
const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const DEFAULT_RETRY_BASE_DELAY: Duration = Duration::from_millis(250);
const MAX_TRANSIENT_RETRIES: u32 = 3;

fn bundled_google_client_id() -> Option<&'static str> {
    option_env!("NEXUS_GOOGLE_CLIENT_ID")
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn bundled_google_client_secret() -> Option<&'static str> {
    option_env!("NEXUS_GOOGLE_CLIENT_SECRET")
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn env_google_client_id() -> Option<String> {
    std::env::var("NEXUS_GOOGLE_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| bundled_google_client_id().map(str::to_string))
}

fn env_google_client_secret() -> Option<String> {
    std::env::var("NEXUS_GOOGLE_CLIENT_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| bundled_google_client_secret().map(str::to_string))
}

fn resolve_oauth_client(
    input_id: Option<&str>,
    input_secret: Option<&str>,
    existing_id: Option<&str>,
    existing_secret: Option<&str>,
    env_id: Option<&str>,
    env_secret: Option<&str>,
) -> Option<(String, Option<String>)> {
    let clean = |v: Option<&str>| {
        v.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let explicit_id = clean(input_id);
    let saved_id = clean(existing_id);
    let fallback_id = clean(env_id);

    let client_id = explicit_id
        .clone()
        .or_else(|| saved_id.clone())
        .or_else(|| fallback_id.clone())?;

    let explicit_secret = clean(input_secret);
    let client_secret = if explicit_secret.is_some() {
        explicit_secret
    } else if input_secret.is_some()
        && explicit_id.is_some()
        && explicit_id != saved_id
        && explicit_id != fallback_id
    {
        None
    } else if explicit_id.is_some() && explicit_id != saved_id && explicit_id == fallback_id {
        clean(env_secret)
    } else if explicit_id.is_some() && explicit_id != saved_id {
        None
    } else {
        clean(existing_secret).or_else(|| clean(env_secret))
    };

    Some((client_id, client_secret))
}

/// Configurable OAuth endpoints (injectable for `wiremock` integration tests).
#[derive(Debug, Clone)]
pub struct GoogleOAuthEndpoints {
    pub auth_url: String,
    pub token_url: String,
    pub revoke_url: String,
    pub userinfo_url: String,
}

impl Default for GoogleOAuthEndpoints {
    fn default() -> Self {
        Self {
            auth_url: GOOGLE_AUTH_URL.to_string(),
            token_url: GOOGLE_TOKEN_URL.to_string(),
            revoke_url: GOOGLE_REVOKE_URL.to_string(),
            userinfo_url: GOOGLE_USERINFO_URL.to_string(),
        }
    }
}

/// RFC 3986 percent-encoding for URL query/form components.
pub(crate) fn percent_encode(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub(crate) fn encode_form_urlencoded(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                if let Some(val) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(val);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn decode_query_params(query: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

/// Ephemeral PKCE (`S256`) verifier, challenge, and CSRF `state` token.
#[derive(Debug, Clone)]
pub struct PkceChallenge {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let mut verifier_bytes = [0u8; 32];
        let mut state_bytes = [0u8; 24];
        let mut rng = rand::rng();
        rng.fill_bytes(&mut verifier_bytes);
        rng.fill_bytes(&mut state_bytes);

        let code_verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes);
        let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);

        let digest = Sha256::digest(code_verifier.as_bytes());
        let code_challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest);

        Self {
            code_verifier,
            code_challenge,
            state,
        }
    }
}

/// Computes least-privilege OAuth scopes dynamically from enabled Google MCP servers.
fn requires_oauth(server: &crate::config::McpServerConfig) -> bool {
    use crate::config::McpServerMode;
    server.enabled
        && match server.effective_mode() {
            McpServerMode::Mock => false,
            McpServerMode::LiveNative => true,
            McpServerMode::Stdio => server.env.iter().any(|(k, v)| {
                v == "{google_oauth:access_token}"
                    || (matches!(
                        k.as_str(),
                        "GOOGLE_ACCESS_TOKEN" | "GOOGLE_OAUTH_ACCESS_TOKEN"
                    ) && v.trim().is_empty())
            }),
        }
}
const GOOGLE_WORKSPACE_SERVER_IDS: [&str; 4] =
    ["gmail", "google-sheets", "google-drive", "google-calendar"];

fn include_server(server: &crate::config::McpServerConfig, has_explicit_oauth: bool) -> bool {
    if has_explicit_oauth {
        requires_oauth(server)
    } else {
        server.enabled
    }
}

pub fn scopes_for_config(config: &NexusConfig) -> Vec<String> {
    let mut scopes = vec!["https://www.googleapis.com/auth/userinfo.email".to_string()];

    let mut push_unique = |scope: &str| {
        if !scopes.iter().any(|existing| existing == scope) {
            scopes.push(scope.to_string());
        }
    };

    // Preserve explicit least-privilege scoping when at least one Google server
    // is already configured for live OAuth. On a fresh profile where all enabled
    // Google servers start in `mock`, request least-privilege scopes for all
    // enabled Google Workspace servers so one Connect flow works immediately.
    let has_explicit_oauth = GOOGLE_WORKSPACE_SERVER_IDS
        .iter()
        .any(|id| config.mcp_servers.get(*id).is_some_and(requires_oauth));

    if let Some(gmail) = config.mcp_servers.get("gmail")
        && include_server(gmail, has_explicit_oauth)
    {
        // Least privilege: never request full mail access or gmail.send.
        push_unique("https://www.googleapis.com/auth/gmail.readonly");
        if gmail.permission_for("create_draft") != ToolPermission::Deny {
            push_unique("https://www.googleapis.com/auth/gmail.compose");
        }
    }

    if let Some(sheets) = config.mcp_servers.get("google-sheets")
        && include_server(sheets, has_explicit_oauth)
    {
        if ["append_rows", "update_sheet"]
            .iter()
            .any(|tool| sheets.permission_for(tool) != ToolPermission::Deny)
        {
            push_unique("https://www.googleapis.com/auth/spreadsheets");
        } else {
            push_unique("https://www.googleapis.com/auth/spreadsheets.readonly");
        }
    }

    if let Some(drive) = config.mcp_servers.get("google-drive")
        && include_server(drive, has_explicit_oauth)
    {
        push_unique("https://www.googleapis.com/auth/drive.readonly");
        let write_allowed = ["upload_file", "update_file", "share_file"]
            .iter()
            .any(|tool| drive.permission_for(tool) != ToolPermission::Deny);
        if write_allowed {
            push_unique("https://www.googleapis.com/auth/drive.file");
        }
    }

    if let Some(cal) = config.mcp_servers.get("google-calendar")
        && include_server(cal, has_explicit_oauth)
    {
        let create_allowed = cal.permission_for("create_event") != ToolPermission::Deny;
        let update_allowed = cal.permission_for("update_event") != ToolPermission::Deny;
        if create_allowed || update_allowed {
            push_unique("https://www.googleapis.com/auth/calendar.events");
        } else {
            push_unique("https://www.googleapis.com/auth/calendar.readonly");
        }
    }

    scopes
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserInfoResponse {
    email: Option<String>,
}

/// Active loopback OAuth session waiting for Google's browser redirect callback.
pub struct PendingOAuthFlow {
    listener: TcpListener,
    pkce: PkceChallenge,
    client_id: String,
    client_secret: Option<String>,
    scopes: Vec<String>,
    redirect_uri: String,
    authorization_url: String,
    auth_path: PathBuf,
    http: reqwest::Client,
    endpoints: GoogleOAuthEndpoints,
    timeout: Duration,
    retry_base_delay: Duration,
}

impl PendingOAuthFlow {
    /// Returns the URL to open in the user's system browser.
    pub fn authorization_url(&self) -> &str {
        &self.authorization_url
    }

    /// Returns the bound `http://127.0.0.1:<port>/callback` URI.
    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Returns the CSRF `state` token (useful for loopback tests).
    pub fn state(&self) -> &str {
        &self.pkce.state
    }

    /// Returns the PKCE `code_verifier` (useful for tests).
    pub fn code_verifier(&self) -> &str {
        &self.pkce.code_verifier
    }

    /// Returns the PKCE `S256` `code_challenge`.
    pub fn code_challenge(&self) -> &str {
        &self.pkce.code_challenge
    }

    /// Returns the requested OAuth scopes.
    pub fn scopes(&self) -> &[String] {
        &self.scopes
    }

    /// Returns the immediate response DTO for Tauri/CLI callers.
    pub fn start_response(&self) -> StartGoogleOAuthResponse {
        StartGoogleOAuthResponse {
            authorization_url: self.authorization_url.clone(),
            redirect_uri: self.redirect_uri.clone(),
            scopes: self.scopes.clone(),
        }
    }

    /// Overrides the callback wait timeout (intended for unit tests).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Awaits the single loopback `/callback` request, validates CSRF `state`,
    /// exchanges the authorization code for tokens, fetches the connected email,
    /// and saves the credentials to `auth.json` (`0600` on Unix).
    pub async fn wait_for_callback(self) -> Result<GoogleAuthStatus, NexusError> {
        let auth_path = self.auth_path.clone();
        let timeout = self.timeout;
        let wait_result = tokio::time::timeout(timeout, self.accept_loop()).await;
        match wait_result {
            Ok(res) => res,
            Err(_) => Err(NexusError::Message(format!(
                "Google OAuth timed out after {} seconds waiting for browser callback on {}",
                timeout.as_secs(),
                auth_path.display()
            ))),
        }
    }

    async fn accept_loop(self) -> Result<GoogleAuthStatus, NexusError> {
        loop {
            let (mut stream, peer_addr) =
                self.listener.accept().await.map_err(|e| {
                    NexusError::Message(format!("OAuth loopback accept failed: {e}"))
                })?;

            if !peer_addr.ip().is_loopback() {
                let _ = write_html_response(
                    &mut stream,
                    "403 Forbidden",
                    "Loopback Only",
                    "Only local loopback callbacks are accepted.",
                    false,
                )
                .await;
                continue;
            }

            let Some((path, query)) = read_http_target(&mut stream).await? else {
                let _ = write_html_response(
                    &mut stream,
                    "400 Bad Request",
                    "Malformed Request",
                    "Invalid HTTP callback request.",
                    false,
                )
                .await;
                continue;
            };

            if path != "/callback" {
                let _ = write_html_response(
                    &mut stream,
                    "404 Not Found",
                    "Not Found",
                    "Waiting for /callback.",
                    false,
                )
                .await;
                continue;
            }

            let params = decode_query_params(&query);

            if let Some(oauth_err) = params.get("error").filter(|e| !e.is_empty()) {
                let desc = params
                    .get("error_description")
                    .map(String::as_str)
                    .unwrap_or("Authorization denied or cancelled.");
                let safe_msg = redact(&format!("{oauth_err}: {desc}")).into_owned();
                let _ = write_html_response(
                    &mut stream,
                    "400 Bad Request",
                    "Google Sign-In Cancelled",
                    &safe_msg,
                    false,
                )
                .await;
                return Err(NexusError::Message(format!(
                    "Google OAuth failed: {safe_msg}"
                )));
            }

            let returned_state = params.get("state").map(String::as_str).unwrap_or("");
            if returned_state != self.pkce.state {
                let _ = write_html_response(
                    &mut stream,
                    "400 Bad Request",
                    "Security Check Failed",
                    "OAuth state verification failed (possible CSRF). Please retry from NEXUS.",
                    false,
                )
                .await;
                return Err(NexusError::Message("OAuth CSRF state mismatch".into()));
            }

            let Some(code) = params.get("code").filter(|c| !c.trim().is_empty()) else {
                let _ = write_html_response(
                    &mut stream,
                    "400 Bad Request",
                    "Missing Authorization Code",
                    "Google did not return an authorization code. Please retry from NEXUS.",
                    false,
                )
                .await;
                return Err(NexusError::Message(
                    "Google OAuth callback missing authorization code".into(),
                ));
            };

            match self.exchange_code_and_persist(code).await {
                Ok(status) => {
                    let email_note = status
                        .account_email
                        .as_deref()
                        .map(|e| format!("Connected as {e}. You may close this tab and return to NEXUS."))
                        .unwrap_or_else(|| {
                            "Google Workspace connected. You may close this tab and return to NEXUS."
                                .to_string()
                        });
                    let _ = write_html_response(
                        &mut stream,
                        "200 OK",
                        "NEXUS Connected",
                        &email_note,
                        true,
                    )
                    .await;
                    return Ok(status);
                }
                Err(err) => {
                    let safe_err = redact(&err.to_string()).into_owned();
                    let _ = write_html_response(
                        &mut stream,
                        "502 Bad Gateway",
                        "Token Exchange Failed",
                        &safe_err,
                        false,
                    )
                    .await;
                    return Err(err);
                }
            }
        }
    }

    async fn exchange_code_and_persist(&self, code: &str) -> Result<GoogleAuthStatus, NexusError> {
        let mut form: Vec<(&str, &str)> = vec![
            ("code", code),
            ("client_id", self.client_id.as_str()),
            ("code_verifier", self.pkce.code_verifier.as_str()),
            ("redirect_uri", self.redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ];
        if let Some(secret) = self.client_secret.as_deref().filter(|s| !s.is_empty()) {
            form.push(("client_secret", secret));
        }
        let body = encode_form_urlencoded(&form);

        let token_resp = post_form_with_retry(
            &self.auth_path,
            &self.http,
            &self.endpoints.token_url,
            &body,
            self.retry_base_delay,
        )
        .await?;

        let access_token = token_resp
            .access_token
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                NexusError::Message("Google OAuth token response missing access_token".into())
            })?;

        let mut store = AuthStore::load(&self.auth_path)?;
        let prev_refresh = store
            .google_oauth()
            .and_then(|g| g.refresh_token.clone())
            .filter(|s| !s.trim().is_empty());
        let refresh_token = token_resp
            .refresh_token
            .filter(|s| !s.trim().is_empty())
            .or(prev_refresh);

        let expires_in = token_resp.expires_in.unwrap_or(3600).max(60);
        let expires_at = now_unix() + expires_in;
        let granted_scopes = token_resp
            .scope
            .as_deref()
            .map(|s| s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| self.scopes.clone());

        let account_email = fetch_account_email(
            &self.auth_path,
            &self.http,
            &self.endpoints.userinfo_url,
            &access_token,
        )
        .await
        .or_else(|| store.google_oauth().and_then(|g| g.account_email.clone()));

        let tokens = GoogleOAuthTokens {
            client_id: self.client_id.clone(),
            client_secret: self.client_secret.clone(),
            access_token,
            refresh_token,
            expires_at,
            granted_scopes,
            account_email,
        };

        store.set_google_oauth(tokens);
        store.save(&self.auth_path)?;

        Ok(build_status(store.google_oauth(), false))
    }
}

/// Thread-safe Google OAuth 2.0 token manager with single-flight refresh locking.
pub struct GoogleAuthManager {
    auth_path: PathBuf,
    refresh_lock: Mutex<()>,
    http: reqwest::Client,
    endpoints: GoogleOAuthEndpoints,
    retry_base_delay: Duration,
    reauth_required: AtomicBool,
}

impl std::fmt::Debug for GoogleAuthManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleAuthManager")
            .field("auth_path", &self.auth_path)
            .field(
                "reauth_required",
                &self.reauth_required.load(Ordering::Relaxed),
            )
            .finish()
    }
}

fn check_cloud(auth_path: &std::path::Path) -> Result<(), NexusError> {
    let path = auth_path.with_file_name(crate::config::CONFIG_FILE);
    if path.try_exists()? {
        let cfg = crate::config::parse_config(&std::fs::read_to_string(&path)?, &path, &|key| {
            std::env::var(key).ok()
        })?;
        if cfg.privacy.is_local_only_enforced() {
            return Err(NexusError::LocalOnlyPolicyBlocked(
                "Google access blocked by Local-only mode".into(),
            ));
        }
    }
    Ok(())
}
impl GoogleAuthManager {
    pub(crate) fn check_cloud(&self) -> Result<(), NexusError> {
        check_cloud(&self.auth_path)
    }

    pub fn new(auth_path: impl Into<PathBuf>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(DEFAULT_HTTP_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            auth_path: auth_path.into(),
            refresh_lock: Mutex::new(()),
            http,
            endpoints: GoogleOAuthEndpoints::default(),
            retry_base_delay: DEFAULT_RETRY_BASE_DELAY,
            reauth_required: AtomicBool::new(false),
        }
    }

    pub fn with_http_and_endpoints(
        auth_path: impl Into<PathBuf>,
        http: reqwest::Client,
        endpoints: GoogleOAuthEndpoints,
    ) -> Self {
        Self {
            auth_path: auth_path.into(),
            refresh_lock: Mutex::new(()),
            http,
            endpoints,
            retry_base_delay: DEFAULT_RETRY_BASE_DELAY,
            reauth_required: AtomicBool::new(false),
        }
    }

    pub fn with_retry_base_delay(mut self, delay: Duration) -> Self {
        self.retry_base_delay = delay;
        self
    }

    pub fn auth_path(&self) -> &Path {
        &self.auth_path
    }

    pub fn is_reauth_required(&self) -> bool {
        self.reauth_required.load(Ordering::Acquire)
    }

    pub fn mark_reauth_cleared(&self) {
        self.reauth_required.store(false, Ordering::Release);
    }

    /// Returns safe connection metadata from `auth.json` (never raw tokens).
    pub fn status(&self) -> Result<GoogleAuthStatus, NexusError> {
        let store = AuthStore::load(&self.auth_path)?;
        let reauth = self.reauth_required.load(Ordering::Acquire)
            || store.google_oauth().is_some_and(|g| {
                !g.client_id.is_empty() && g.access_token.is_empty() && g.refresh_token.is_none()
            });
        Ok(build_status(store.google_oauth(), reauth))
    }

    /// Binds an ephemeral `127.0.0.1:0` loopback listener and constructs a PKCE (`S256`)
    /// authorization request with least-privilege scopes for enabled Google plugins.
    pub async fn start_pkce_flow(
        &self,
        config: &NexusConfig,
        input: StartGoogleOAuthInput,
    ) -> Result<PendingOAuthFlow, NexusError> {
        let store = AuthStore::load(&self.auth_path)?;
        if config.privacy.is_local_only_enforced() {
            return Err(NexusError::LocalOnlyPolicyBlocked(
                "OAuth blocked by Local-only mode".into(),
            ));
        }
        self.check_cloud()?;
        let existing = store.google_oauth();
        let env_id = env_google_client_id();
        let env_secret = env_google_client_secret();
        let (client_id, client_secret) = resolve_oauth_client(
            input.client_id.as_deref(),
            input.client_secret.as_deref(),
            existing.map(|g| g.client_id.as_str()),
            existing.and_then(|g| g.client_secret.as_deref()),
            env_id.as_deref(),
            env_secret.as_deref(),
        )
        .ok_or_else(|| {
            NexusError::Message(
                "Google OAuth Client ID is required. Enter your Desktop OAuth Client ID or set NEXUS_GOOGLE_CLIENT_ID."
                    .into(),
            )
        })?;

        let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| {
            NexusError::Message(format!("Failed to bind OAuth loopback listener: {e}"))
        })?;
        let local_addr = listener.local_addr().map_err(|e| {
            NexusError::Message(format!("Failed to read OAuth loopback address: {e}"))
        })?;
        let redirect_uri = format!("http://127.0.0.1:{}/callback", local_addr.port());

        let pkce = PkceChallenge::generate();
        let scopes = scopes_for_config(config);
        let scope_str = scopes.join(" ");

        let query = encode_form_urlencoded(&[
            ("client_id", client_id.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", scope_str.as_str()),
            ("code_challenge", pkce.code_challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", pkce.state.as_str()),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ]);
        let separator = if self.endpoints.auth_url.contains('?') {
            "&"
        } else {
            "?"
        };
        let authorization_url = format!("{}{separator}{query}", self.endpoints.auth_url);

        Ok(PendingOAuthFlow {
            listener,
            pkce,
            client_id,
            client_secret,
            scopes,
            redirect_uri,
            authorization_url,
            auth_path: self.auth_path.clone(),
            http: self.http.clone(),
            endpoints: self.endpoints.clone(),
            timeout: DEFAULT_OAUTH_TIMEOUT,
            retry_base_delay: self.retry_base_delay,
        })
    }

    /// Returns a valid Google OAuth access token, refreshing atomically under a
    /// `tokio::sync::Mutex` lock whenever within 5 minutes of expiry.
    pub async fn get_valid_access_token(&self) -> Result<String, NexusError> {
        self.get_token_inner(false).await
    }

    /// Forces a single-flight token refresh (used after an HTTP `401` response).
    pub async fn force_refresh_access_token(&self) -> Result<String, NexusError> {
        self.get_token_inner(true).await
    }

    async fn get_token_inner(&self, force_refresh: bool) -> Result<String, NexusError> {
        self.check_cloud()?;
        let now = now_unix();
        if !force_refresh && !self.reauth_required.load(Ordering::Acquire) {
            let store = AuthStore::load(&self.auth_path)?;
            if let Some(tokens) = store.google_oauth()
                && !tokens.access_token.trim().is_empty()
                && tokens.expires_at > now + REFRESH_WINDOW_SECS
            {
                return Ok(tokens.access_token.clone());
            }
        }

        let _guard = self.refresh_lock.lock().await;

        let now = now_unix();
        let mut store = AuthStore::load(&self.auth_path)?;
        let Some(existing) = store.google_oauth().cloned() else {
            return Err(NexusError::ReauthRequired(
                "Google Workspace account is not connected. Please sign in with Google OAuth."
                    .into(),
            ));
        };

        // Another concurrent task may have refreshed while we awaited `refresh_lock`.
        if !force_refresh
            && !existing.access_token.trim().is_empty()
            && existing.expires_at > now + REFRESH_WINDOW_SECS
        {
            self.reauth_required.store(false, Ordering::Release);
            return Ok(existing.access_token);
        }

        let Some(refresh_token) = existing
            .refresh_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            self.persist_reauth_state(&mut store, existing)?;
            return Err(NexusError::ReauthRequired(
                "Google OAuth refresh token is missing. Please re-authenticate.".into(),
            ));
        };

        let mut form: Vec<(&str, &str)> = vec![
            ("client_id", existing.client_id.as_str()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ];
        if let Some(secret) = existing
            .client_secret
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            form.push(("client_secret", secret));
        }
        let body = encode_form_urlencoded(&form);

        match post_form_with_retry(
            &self.auth_path,
            &self.http,
            &self.endpoints.token_url,
            &body,
            self.retry_base_delay,
        )
        .await
        {
            Ok(resp) => {
                let access_token = resp
                    .access_token
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        NexusError::Message(
                            "Google OAuth refresh response missing access_token".into(),
                        )
                    })?;
                let expires_in = resp.expires_in.unwrap_or(3600).max(60);
                let mut updated = existing;
                updated.access_token = access_token.clone();
                if let Some(new_rt) = resp.refresh_token.filter(|s| !s.trim().is_empty()) {
                    updated.refresh_token = Some(new_rt);
                }
                if let Some(scope_str) = resp.scope {
                    let parsed: Vec<String> =
                        scope_str.split_whitespace().map(str::to_string).collect();
                    if !parsed.is_empty() {
                        updated.granted_scopes = parsed;
                    }
                }
                updated.expires_at = now_unix() + expires_in;
                store.set_google_oauth(updated);
                store.save(&self.auth_path)?;
                self.reauth_required.store(false, Ordering::Release);
                Ok(access_token)
            }
            Err(NexusError::ReauthRequired(reason)) => {
                self.persist_reauth_state(&mut store, existing)?;
                Err(NexusError::ReauthRequired(reason))
            }
            Err(other) => Err(other),
        }
    }

    fn persist_reauth_state(
        &self,
        store: &mut AuthStore,
        mut existing: GoogleOAuthTokens,
    ) -> Result<(), NexusError> {
        self.reauth_required.store(true, Ordering::Release);
        existing.access_token.clear();
        existing.refresh_token = None;
        existing.expires_at = 0;
        store.set_google_oauth(existing);
        store.save(&self.auth_path)?;
        Ok(())
    }

    /// Calls Google's OAuth token revocation endpoint (best-effort) and clears
    /// `googleOAuth` from `auth.json` (`0600` on Unix).
    pub async fn revoke_and_disconnect(&self) -> Result<GoogleAuthStatus, NexusError> {
        self.check_cloud()?;
        let _guard = self.refresh_lock.lock().await;
        let mut store = AuthStore::load(&self.auth_path)?;

        if let Some(tokens) = store.google_oauth() {
            let token_to_revoke = tokens
                .refresh_token
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    (!tokens.access_token.trim().is_empty()).then_some(tokens.access_token.as_str())
                });

            if let Some(token) = token_to_revoke {
                let body = encode_form_urlencoded(&[("token", token)]);
                self.check_cloud()?;
                let _ = self
                    .http
                    .post(&self.endpoints.revoke_url)
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .body(body)
                    .send()
                    .await;
            }
        }

        store.clear_google_oauth();
        store.save(&self.auth_path)?;
        self.reauth_required.store(false, Ordering::Release);
        Ok(build_status(None, false))
    }
}

fn build_status(tokens: Option<&GoogleOAuthTokens>, reauth_required: bool) -> GoogleAuthStatus {
    let now = now_unix();
    let env_id = env_google_client_id();
    let env_secret_present = env_google_client_secret().is_some();
    match tokens {
        None => GoogleAuthStatus {
            client_id_configured: env_id.is_some(),
            client_id: env_id,
            has_client_secret: env_secret_present,
            ..GoogleAuthStatus::default()
        },
        Some(t) => {
            let saved_id = (!t.client_id.trim().is_empty()).then(|| t.client_id.clone());
            let client_id = saved_id.clone().or(env_id);
            let client_id_configured = client_id.is_some();
            let has_client_secret = if saved_id.is_some() {
                t.client_secret
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
            } else {
                env_secret_present
            };
            let has_token = !t.access_token.trim().is_empty() || t.refresh_token.is_some();
            let is_expired = t.expires_at <= now;
            let connected = has_token && !reauth_required;
            GoogleAuthStatus {
                connected,
                reauth_required,
                client_id_configured,
                client_id,
                has_client_secret,
                account_email: t.account_email.clone(),
                granted_scopes: t.granted_scopes.clone(),
                expires_at: (t.expires_at > 0).then_some(t.expires_at),
                is_expired,
            }
        }
    }
}

async fn post_form_with_retry(
    auth_path: &std::path::Path,
    http: &reqwest::Client,
    url: &str,
    form_body: &str,
    base_delay: Duration,
) -> Result<TokenResponse, NexusError> {
    let mut attempt: u32 = 0;
    loop {
        check_cloud(auth_path)?;
        let resp = http
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form_body.to_string())
            .send()
            .await
            .map_err(|e| {
                NexusError::Message(format!(
                    "Google OAuth HTTP request failed: {}",
                    redact(&e.to_string())
                ))
            })?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if (status.as_u16() == 429 || status.as_u16() == 503) && attempt < MAX_TRANSIENT_RETRIES {
            let delay = backoff_with_jitter(base_delay, attempt);
            tokio::time::sleep(delay).await;
            attempt += 1;
            continue;
        }

        let parsed: Option<TokenResponse> = serde_json::from_str(&text).ok();
        if status.is_success() {
            if let Some(tok) = parsed {
                if let Some(err_code) = tok.error.as_deref() {
                    if err_code.eq_ignore_ascii_case("invalid_grant") {
                        return Err(NexusError::ReauthRequired(
                            "Google OAuth grant is expired or revoked (invalid_grant).".into(),
                        ));
                    }
                    let desc = tok.error_description.as_deref().unwrap_or(err_code);
                    return Err(NexusError::Message(format!(
                        "Google OAuth error ({err_code}): {}",
                        redact(desc)
                    )));
                }
                return Ok(tok);
            }
            return Err(NexusError::Message(
                "Google OAuth token endpoint returned invalid JSON".into(),
            ));
        }

        if let Some(tok) = parsed {
            if tok
                .error
                .as_deref()
                .is_some_and(|e| e.eq_ignore_ascii_case("invalid_grant"))
            {
                return Err(NexusError::ReauthRequired(
                    "Google OAuth refresh token is expired or revoked (invalid_grant).".into(),
                ));
            }
            if let Some(err_code) = tok.error.as_deref() {
                let desc = tok.error_description.as_deref().unwrap_or(err_code);
                return Err(NexusError::Message(format!(
                    "Google OAuth token request failed ({status} {err_code}): {}",
                    redact(desc)
                )));
            }
        }

        if text.to_ascii_lowercase().contains("invalid_grant") {
            return Err(NexusError::ReauthRequired(
                "Google OAuth refresh token is expired or revoked (invalid_grant).".into(),
            ));
        }

        return Err(NexusError::Message(format!(
            "Google OAuth token request failed with HTTP {status}: {}",
            redact(&text)
        )));
    }
}

async fn fetch_account_email(
    auth_path: &std::path::Path,
    http: &reqwest::Client,
    userinfo_url: &str,
    access_token: &str,
) -> Option<String> {
    check_cloud(auth_path).ok()?;
    let resp = http
        .get(userinfo_url)
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let info: UserInfoResponse = resp.json().await.ok()?;
    info.email.filter(|e| !e.trim().is_empty())
}

pub(crate) fn backoff_with_jitter(base_delay: Duration, attempt: u32) -> Duration {
    if base_delay.is_zero() {
        return Duration::ZERO;
    }
    let factor = 1u32.checked_shl(attempt.min(6)).unwrap_or(64);
    let exp_ms = base_delay.as_millis().saturating_mul(u128::from(factor));
    let mut bytes = [0u8; 2];
    rand::rng().fill_bytes(&mut bytes);
    let jitter_pct = u128::from(u16::from_le_bytes(bytes) % 35);
    let total_ms = exp_ms + (exp_ms * jitter_pct) / 100;
    Duration::from_millis(total_ms.min(8_000) as u64)
}

async fn read_http_target(stream: &mut TcpStream) -> Result<Option<(String, String)>, NexusError> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|e| NexusError::Message(format!("Failed reading OAuth callback: {e}")))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= 16_384 {
            break;
        }
    }
    let raw = String::from_utf8_lossy(&buf);
    let Some(request_line) = raw.lines().next() else {
        return Ok(None);
    };
    let mut parts = request_line.split_whitespace();
    let _method = parts.next();
    let Some(target) = parts.next() else {
        return Ok(None);
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Ok(Some((path.to_string(), query.to_string())))
}

async fn write_html_response(
    stream: &mut TcpStream,
    status: &str,
    title: &str,
    message: &str,
    success: bool,
) -> std::io::Result<()> {
    let accent = if success { "#6EE7B7" } else { "#F59E0B" };
    let safe_title = html_escape(title);
    let safe_msg = html_escape(message);
    let body = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{safe_title} · NEXUS</title>
<style>
  body {{ margin:0; font-family:Inter,-apple-system,BlinkMacSystemFont,sans-serif; background:#0B0E11; color:#F1F5F9; display:flex; align-items:center; justify-content:center; min-height:100vh; }}
  .card {{ max-width:440px; padding:28px; border-radius:14px; background:#12161B; border:1px solid #1F262E; box-shadow:0 20px 50px rgba(0,0,0,.45); }}
  .badge {{ display:inline-block; font-size:11px; font-weight:600; letter-spacing:.06em; text-transform:uppercase; color:{accent}; margin-bottom:10px; }}
  h1 {{ margin:0 0 8px; font-size:20px; font-weight:600; }}
  p {{ margin:0; font-size:14px; line-height:1.5; color:#94A3B8; }}
</style>
</head>
<body>
  <div class="card">
    <div class="badge">NEXUS · Google Workspace OAuth</div>
    <h1>{safe_title}</h1>
    <p>{safe_msg}</p>
  </div>
</body>
</html>"#
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tempfile::TempDir;
    use wiremock::matchers::{body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    #[test]
    fn pkce_s256_challenge_and_least_privilege_scopes() {
        let pkce = PkceChallenge::generate();
        assert!(pkce.code_verifier.len() >= 43);
        assert!(pkce.state.len() >= 32);
        let expected_digest = Sha256::digest(pkce.code_verifier.as_bytes());
        let expected_challenge =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(expected_digest);
        assert_eq!(pkce.code_challenge, expected_challenge);

        let mut cfg = NexusConfig::default();
        // Fresh default profile (all 4 Google servers enabled in mock) requests
        // least-privilege scopes for all enabled Google Workspace services.
        let default_scopes = scopes_for_config(&cfg);
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/userinfo.email".to_string())
        );
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/gmail.readonly".to_string())
        );
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/gmail.compose".to_string())
        );
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/spreadsheets".to_string())
        );
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/drive.readonly".to_string())
        );
        assert!(default_scopes.contains(&"https://www.googleapis.com/auth/drive.file".to_string()));
        assert!(
            default_scopes.contains(&"https://www.googleapis.com/auth/calendar.events".to_string())
        );
        assert!(
            !default_scopes
                .iter()
                .any(|s| s.contains("mail.google.com") || s.contains("gmail.send"))
        );

        // Disabling all Google servers requests only userinfo.email.
        for server in cfg.mcp_servers.values_mut() {
            server.enabled = false;
        }
        assert_eq!(scopes_for_config(&cfg).len(), 1);

        // Explicit live_native on a single service narrows scopes to that service only.
        for server in cfg.mcp_servers.values_mut() {
            server.enabled = true;
            server.mode = Some(crate::config::McpServerMode::Mock);
        }
        cfg.mcp_servers.get_mut("gmail").unwrap().mode =
            Some(crate::config::McpServerMode::LiveNative);
        let gmail_only = scopes_for_config(&cfg);
        assert_eq!(gmail_only.len(), 3);
        assert!(gmail_only.contains(&"https://www.googleapis.com/auth/userinfo.email".to_string()));
        assert!(gmail_only.contains(&"https://www.googleapis.com/auth/gmail.readonly".to_string()));
        assert!(gmail_only.contains(&"https://www.googleapis.com/auth/gmail.compose".to_string()));

        // All 4 services explicit live_native.
        for server in cfg.mcp_servers.values_mut() {
            server.mode = Some(crate::config::McpServerMode::LiveNative);
        }
        let scopes = scopes_for_config(&cfg);
        assert!(scopes.contains(&"https://www.googleapis.com/auth/gmail.readonly".to_string()));
        assert!(scopes.contains(&"https://www.googleapis.com/auth/gmail.compose".to_string()));
        assert!(
            !scopes
                .iter()
                .any(|s| s.contains("mail.google.com") || s.contains("gmail.send"))
        );
        assert!(scopes.contains(&"https://www.googleapis.com/auth/spreadsheets".to_string()));
        assert!(scopes.contains(&"https://www.googleapis.com/auth/drive.readonly".to_string()));
        assert!(scopes.contains(&"https://www.googleapis.com/auth/drive.file".to_string()));
        assert!(scopes.contains(&"https://www.googleapis.com/auth/calendar.events".to_string()));

        // Restricting writes downgrades or drops write scopes.
        let gmail = cfg.mcp_servers.get_mut("gmail").unwrap();
        gmail
            .permissions
            .insert("create_draft".into(), ToolPermission::Deny);
        let drive = cfg.mcp_servers.get_mut("google-drive").unwrap();
        for t in ["upload_file", "update_file", "share_file"] {
            drive.permissions.insert(t.into(), ToolPermission::Deny);
        }
        let cal = cfg.mcp_servers.get_mut("google-calendar").unwrap();
        cal.permissions
            .insert("create_event".into(), ToolPermission::Deny);
        cal.permissions
            .insert("update_event".into(), ToolPermission::Deny);
        let sheets = cfg.mcp_servers.get_mut("google-sheets").unwrap();
        for t in ["append_rows", "update_sheet"] {
            sheets.permissions.insert(t.into(), ToolPermission::Deny);
        }
        let restricted = scopes_for_config(&cfg);
        assert!(!restricted.iter().any(|s| s.ends_with("/gmail.compose")));
        assert!(!restricted.iter().any(|s| s.ends_with("/drive.file")));
        assert!(
            restricted
                .iter()
                .any(|s| s.ends_with("/spreadsheets.readonly"))
        );
        assert!(!restricted.iter().any(|s| s.ends_with("/spreadsheets")));
        assert!(
            restricted.contains(&"https://www.googleapis.com/auth/calendar.readonly".to_string())
        );
        assert!(
            !restricted.contains(&"https://www.googleapis.com/auth/calendar.events".to_string())
        );
    }

    #[test]
    fn resolve_oauth_client_never_pairs_mismatched_secret() {
        // Fallback to env/bundled when no input or saved creds exist.
        assert_eq!(
            resolve_oauth_client(None, None, None, None, Some("env-id"), Some("env-sec")),
            Some(("env-id".into(), Some("env-sec".into())))
        );
        // Existing credentials win over env/bundled.
        assert_eq!(
            resolve_oauth_client(
                None,
                None,
                Some("saved-id"),
                Some("saved-sec"),
                Some("env-id"),
                Some("env-sec"),
            ),
            Some(("saved-id".into(), Some("saved-sec".into())))
        );
        // Switching to a brand-new client_id without a secret does not reuse saved secret.
        assert_eq!(
            resolve_oauth_client(
                Some("other-id"),
                Some(""),
                Some("saved-id"),
                Some("saved-sec"),
                Some("env-id"),
                Some("env-sec"),
            ),
            Some(("other-id".into(), None))
        );
        // Explicitly selecting env/bundled client_id keeps its matching secret.
        assert_eq!(
            resolve_oauth_client(
                Some("env-id"),
                Some(""),
                Some("saved-id"),
                Some("saved-sec"),
                Some("env-id"),
                Some("env-sec"),
            ),
            Some(("env-id".into(), Some("env-sec".into())))
        );
        // Missing everywhere returns None.
        assert_eq!(
            resolve_oauth_client(None, None, None, None, None, None),
            None
        );
    }

    #[tokio::test]
    async fn loopback_flow_rejects_csrf_state_mismatch() {
        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        let mgr = GoogleAuthManager::new(&auth_path);
        let flow = mgr
            .start_pkce_flow(
                &NexusConfig::default(),
                StartGoogleOAuthInput {
                    client_id: Some("test-client.apps.googleusercontent.com".into()),
                    client_secret: None,
                },
            )
            .await
            .unwrap()
            .with_timeout(Duration::from_secs(5));

        let callback_base = flow.redirect_uri().to_string();
        let client = test_http();
        let req_fut = tokio::spawn(async move {
            client
                .get(format!("{callback_base}?code=abc&state=tampered-state"))
                .send()
                .await
                .unwrap()
        });

        let err = flow.wait_for_callback().await.unwrap_err();
        assert!(err.to_string().contains("CSRF state mismatch"), "{err}");

        let resp = req_fut.await.unwrap();
        assert_eq!(resp.status().as_u16(), 400);
        assert!(!auth_path.exists());
    }

    #[tokio::test]
    async fn loopback_flow_exchanges_code_fetches_email_and_persists_0600() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=authorization_code"))
            .and(body_string_contains("code=auth-code-999"))
            .and(body_string_contains("code_verifier="))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.freshAccessToken123",
                "refresh_token": "1//0gFreshRefreshToken456",
                "expires_in": 3600,
                "scope": "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/userinfo.email",
                "token_type": "Bearer"
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/userinfo"))
            .and(header("authorization", "Bearer ya29.freshAccessToken123"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "email": "alice@gmail.com"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        let endpoints = GoogleOAuthEndpoints {
            auth_url: format!("{}/auth", server.uri()),
            token_url: format!("{}/token", server.uri()),
            revoke_url: format!("{}/revoke", server.uri()),
            userinfo_url: format!("{}/userinfo", server.uri()),
        };
        let mgr = GoogleAuthManager::with_http_and_endpoints(&auth_path, test_http(), endpoints)
            .with_retry_base_delay(Duration::from_millis(1));

        let flow = mgr
            .start_pkce_flow(
                &NexusConfig::default(),
                StartGoogleOAuthInput {
                    client_id: Some("desktop-client-123".into()),
                    client_secret: Some("GOCSPX-optionalSecret".into()),
                },
            )
            .await
            .unwrap()
            .with_timeout(Duration::from_secs(5));

        assert!(
            flow.authorization_url()
                .contains("code_challenge_method=S256")
        );
        let callback_url = format!(
            "{}?code=auth-code-999&state={}",
            flow.redirect_uri(),
            percent_encode(flow.state())
        );

        let client = test_http();
        let req_fut = tokio::spawn(async move { client.get(&callback_url).send().await.unwrap() });

        let status = flow.wait_for_callback().await.unwrap();
        assert!(status.connected);
        assert_eq!(status.account_email.as_deref(), Some("alice@gmail.com"));
        assert!(status.has_client_secret);

        let resp = req_fut.await.unwrap();
        assert_eq!(resp.status().as_u16(), 200);

        let loaded = AuthStore::load(&auth_path).unwrap();
        let oauth = loaded.google_oauth().unwrap();
        assert_eq!(oauth.access_token, "ya29.freshAccessToken123");
        assert_eq!(
            oauth.refresh_token.as_deref(),
            Some("1//0gFreshRefreshToken456")
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&auth_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[tokio::test]
    async fn concurrent_get_valid_access_token_single_flight_refresh_and_0600() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .and(body_string_contains("refresh_token=1%2F%2F0gOldRefresh"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.refreshedToken999",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        let mut store = AuthStore::default();
        store.set_google_oauth(GoogleOAuthTokens {
            client_id: "desktop-client".into(),
            client_secret: None,
            access_token: "ya29.aboutToExpire".into(),
            refresh_token: Some("1//0gOldRefresh".into()),
            // Within 5-minute refresh window
            expires_at: now_unix() + 60,
            granted_scopes: vec!["https://www.googleapis.com/auth/gmail.readonly".into()],
            account_email: Some("bob@gmail.com".into()),
        });
        store.save(&auth_path).unwrap();

        let endpoints = GoogleOAuthEndpoints {
            token_url: format!("{}/token", server.uri()),
            ..Default::default()
        };
        let mgr = Arc::new(
            GoogleAuthManager::with_http_and_endpoints(&auth_path, test_http(), endpoints)
                .with_retry_base_delay(Duration::from_millis(1)),
        );

        let mut handles = Vec::new();
        for _ in 0..10 {
            let m = mgr.clone();
            handles.push(tokio::spawn(
                async move { m.get_valid_access_token().await },
            ));
        }
        for h in handles {
            let token = h.await.unwrap().unwrap();
            assert_eq!(token, "ya29.refreshedToken999");
        }

        let reloaded = AuthStore::load(&auth_path).unwrap();
        assert_eq!(
            reloaded.google_oauth().unwrap().access_token,
            "ya29.refreshedToken999"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&auth_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[tokio::test]
    async fn refresh_retries_429_and_maps_invalid_grant_to_reauth_required() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
            .up_to_n_times(2)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.afterBackoff",
                "expires_in": 3600
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        let mut store = AuthStore::default();
        store.set_google_oauth(GoogleOAuthTokens {
            client_id: "desktop-client".into(),
            client_secret: None,
            access_token: "ya29.expired".into(),
            refresh_token: Some("1//0gValidRefresh".into()),
            expires_at: now_unix() - 10,
            granted_scopes: vec![],
            account_email: Some("carol@gmail.com".into()),
        });
        store.save(&auth_path).unwrap();

        let endpoints = GoogleOAuthEndpoints {
            token_url: format!("{}/token", server.uri()),
            ..Default::default()
        };
        let mgr = GoogleAuthManager::with_http_and_endpoints(&auth_path, test_http(), endpoints)
            .with_retry_base_delay(Duration::from_millis(1));

        let token = mgr.get_valid_access_token().await.unwrap();
        assert_eq!(token, "ya29.afterBackoff");

        // Now test invalid_grant -> NexusError::ReauthRequired
        let revoked_server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                "error": "invalid_grant",
                "error_description": "Token has been expired or revoked."
            })))
            .expect(1)
            .mount(&revoked_server)
            .await;

        let mut store = AuthStore::load(&auth_path).unwrap();
        let mut oauth = store.google_oauth().unwrap().clone();
        oauth.expires_at = now_unix() - 10;
        store.set_google_oauth(oauth);
        store.save(&auth_path).unwrap();

        let mgr_revoked = GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints {
                token_url: format!("{}/token", revoked_server.uri()),
                ..Default::default()
            },
        )
        .with_retry_base_delay(Duration::from_millis(1));

        let err = mgr_revoked.get_valid_access_token().await.unwrap_err();
        assert!(matches!(err, NexusError::ReauthRequired(_)), "{err:?}");
        let status = mgr_revoked.status().unwrap();
        assert!(!status.connected);
        assert!(status.reauth_required);
        assert_eq!(status.account_email.as_deref(), Some("carol@gmail.com"));
    }

    #[tokio::test]
    async fn revoke_and_disconnect_calls_revoke_and_clears_auth_json() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/revoke"))
            .and(body_string_contains("token=1%2F%2F0gToRevoke"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        let mut store = AuthStore::default();
        store.set_api_key("openai", "sk-keep-me-123456");
        store.set_google_oauth(GoogleOAuthTokens {
            client_id: "desktop-client".into(),
            client_secret: None,
            access_token: "ya29.active".into(),
            refresh_token: Some("1//0gToRevoke".into()),
            expires_at: now_unix() + 3600,
            granted_scopes: vec![],
            account_email: Some("dave@gmail.com".into()),
        });
        store.save(&auth_path).unwrap();

        let mgr = GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints {
                revoke_url: format!("{}/revoke", server.uri()),
                ..Default::default()
            },
        );
        let status = mgr.revoke_and_disconnect().await.unwrap();
        assert!(!status.connected);
        assert!(!status.client_id_configured);

        let reloaded = AuthStore::load(&auth_path).unwrap();
        assert!(reloaded.google_oauth().is_none());
        assert_eq!(reloaded.api_key("openai"), Some("sk-keep-me-123456"));
    }

    #[tokio::test]
    async fn privacy_change_blocks_pending_exchange_refresh_revoke_and_new_flow() {
        let dir = TempDir::new().unwrap();
        let mgr = GoogleAuthManager::new(dir.path().join("auth.json"));
        let input = || StartGoogleOAuthInput {
            client_id: Some("test".into()),
            client_secret: None,
        };
        let cfg = NexusConfig::default();
        let flow = mgr.start_pkce_flow(&cfg, input()).await.unwrap();
        std::fs::write(
            dir.path().join("config.jsonc"),
            r#"{"privacy":{"localOnlyRequests":true}}"#,
        )
        .unwrap();
        assert!(matches!(
            flow.exchange_code_and_persist("unused").await,
            Err(NexusError::LocalOnlyPolicyBlocked(_))
        ));
        assert!(matches!(
            mgr.start_pkce_flow(&cfg, input()).await,
            Err(NexusError::LocalOnlyPolicyBlocked(_))
        ));
        assert!(matches!(
            mgr.force_refresh_access_token().await,
            Err(NexusError::LocalOnlyPolicyBlocked(_))
        ));
        assert!(matches!(
            mgr.revoke_and_disconnect().await,
            Err(NexusError::LocalOnlyPolicyBlocked(_))
        ));
    }
}
