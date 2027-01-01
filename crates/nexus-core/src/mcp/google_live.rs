//! 100% Rust Live Native Google Workspace Connector (`gmail`, `google-sheets`,
//! `google-drive`, `google-calendar`).
//!
//! Uses `reqwest` + [`GoogleAuthManager`] with bounded exponential backoff +
//! jitter for HTTP `429`/`503`, single-flight `401` refresh retry, and strict
//! secret redaction on all errors.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use serde_json::{Value, json};

use crate::NexusError;
use crate::config::McpServerConfig;
use crate::domain::mcp::{McpConnectionTestResult, McpTool, McpToolCallResult};
use crate::mcp::client::{MCP_PROTOCOL_VERSION, McpError, synthetic_tools};
use crate::mcp::google_auth::{GoogleAuthManager, backoff_with_jitter, percent_encode};
use crate::redact::redact;

const DEFAULT_API_TIMEOUT: Duration = Duration::from_secs(20);
const DEFAULT_RETRY_BASE_DELAY: Duration = Duration::from_millis(250);
const MAX_TRANSIENT_RETRIES: u32 = 3;

pub fn is_google_native_server(server_id: &str) -> bool {
    matches!(
        server_id,
        "gmail" | "google-sheets" | "google-drive" | "google-calendar"
    )
}

/// Configurable Google Workspace REST base URLs (overridable for `wiremock` tests).
#[derive(Debug, Clone)]
pub struct GoogleApiEndpoints {
    pub gmail_base: String,
    pub sheets_base: String,
    pub drive_base: String,
    pub drive_upload_base: String,
    pub calendar_base: String,
}

impl Default for GoogleApiEndpoints {
    fn default() -> Self {
        Self {
            gmail_base: "https://gmail.googleapis.com/gmail/v1".into(),
            sheets_base: "https://sheets.googleapis.com/v4".into(),
            drive_base: "https://www.googleapis.com/drive/v3".into(),
            drive_upload_base: "https://www.googleapis.com/upload/drive/v3".into(),
            calendar_base: "https://www.googleapis.com/calendar/v3".into(),
        }
    }
}

/// Zero-sidecar Google Workspace API client backed by [`GoogleAuthManager`].
#[derive(Debug, Clone)]
pub struct GoogleLiveClient {
    auth: Arc<GoogleAuthManager>,
    http: reqwest::Client,
    endpoints: GoogleApiEndpoints,
    retry_base_delay: Duration,
}

type BeforeDispatch<'a> = Option<Box<dyn FnOnce() -> Result<(), McpError> + Send + 'a>>;

impl GoogleLiveClient {
    pub fn new(auth: Arc<GoogleAuthManager>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(DEFAULT_API_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            auth,
            http,
            endpoints: GoogleApiEndpoints::default(),
            retry_base_delay: DEFAULT_RETRY_BASE_DELAY,
        }
    }

    pub fn with_http_and_endpoints(
        auth: Arc<GoogleAuthManager>,
        http: reqwest::Client,
        endpoints: GoogleApiEndpoints,
    ) -> Self {
        Self {
            auth,
            http,
            endpoints,
            retry_base_delay: DEFAULT_RETRY_BASE_DELAY,
        }
    }

    pub fn with_retry_base_delay(mut self, delay: Duration) -> Self {
        self.retry_base_delay = delay;
        self
    }

    pub fn list_tools(&self, server_id: &str, cfg: &McpServerConfig) -> Vec<McpTool> {
        synthetic_tools(server_id, cfg)
    }

    pub async fn test_connection(
        &self,
        server_id: &str,
        cfg: &McpServerConfig,
    ) -> McpConnectionTestResult {
        let start = Instant::now();
        let tools = self.list_tools(server_id, cfg);
        let auth_status = match self.auth.status() {
            Ok(s) => s,
            Err(err) => {
                return McpConnectionTestResult {
                    server_id: server_id.to_string(),
                    ok: false,
                    mode: "live_native".into(),
                    latency_ms: start.elapsed().as_millis() as u64,
                    protocol_version: None,
                    server_info: None,
                    tool_count: tools.len(),
                    message: redact(&err.to_string()).into_owned(),
                };
            }
        };

        if let Err(err) = self.auth.get_valid_access_token().await {
            return McpConnectionTestResult {
                server_id: server_id.to_string(),
                ok: false,
                mode: "live_native".into(),
                latency_ms: start.elapsed().as_millis() as u64,
                protocol_version: None,
                server_info: None,
                tool_count: tools.len(),
                message: redact(&err.to_string()).into_owned(),
            };
        }

        let probe_res: Result<String, McpError> = match server_id {
            "gmail" => {
                let url = format!("{}/users/me/profile", self.endpoints.gmail_base);
                let v = self
                    .request_json(reqwest::Method::GET, &url, None, &mut None)
                    .await;
                v.map(|data| {
                    let email = data
                        .get("emailAddress")
                        .and_then(Value::as_str)
                        .or(auth_status.account_email.as_deref())
                        .unwrap_or("connected account");
                    format!("Connected to Gmail API as {email}")
                })
            }
            "google-drive" => {
                let url = format!("{}/about?fields=user", self.endpoints.drive_base);
                let v = self
                    .request_json(reqwest::Method::GET, &url, None, &mut None)
                    .await;
                v.map(|data| {
                    let email = data["user"]["emailAddress"]
                        .as_str()
                        .or(auth_status.account_email.as_deref())
                        .unwrap_or("connected account");
                    format!("Connected to Google Drive API as {email}")
                })
            }
            "google-calendar" => {
                let url = format!("{}/calendars/primary", self.endpoints.calendar_base);
                let v = self
                    .request_json(reqwest::Method::GET, &url, None, &mut None)
                    .await;
                v.map(|data| {
                    let summary = data["summary"]
                        .as_str()
                        .or(auth_status.account_email.as_deref())
                        .unwrap_or("primary calendar");
                    format!("Connected to Google Calendar API ({summary})")
                })
            }
            "google-sheets" => {
                let has_scope = auth_status.granted_scopes.is_empty()
                    || auth_status
                        .granted_scopes
                        .iter()
                        .any(|s| s.contains("spreadsheets") || s.contains("drive"));
                if has_scope {
                    let email = auth_status
                        .account_email
                        .as_deref()
                        .unwrap_or("connected account");
                    Ok(format!("Google Sheets OAuth ready ({email})"))
                } else {
                    Err(McpError::ReauthRequired(
                        "Google Sheets scope not granted. Please re-authenticate with Google."
                            .into(),
                    ))
                }
            }
            other => Err(McpError::InvalidConfig(format!(
                "`{other}` is not a built-in live Google Workspace connector"
            ))),
        };

        let latency_ms = start.elapsed().as_millis() as u64;
        match probe_res {
            Ok(msg) => McpConnectionTestResult {
                server_id: server_id.to_string(),
                ok: true,
                mode: "live_native".into(),
                latency_ms,
                protocol_version: Some(MCP_PROTOCOL_VERSION.into()),
                server_info: Some(format!("nexus-google-live-{server_id} v{}", crate::VERSION)),
                tool_count: tools.len(),
                message: msg,
            },
            Err(err) => McpConnectionTestResult {
                server_id: server_id.to_string(),
                ok: false,
                mode: "live_native".into(),
                latency_ms,
                protocol_version: None,
                server_info: None,
                tool_count: tools.len(),
                message: redact(&err.to_string()).into_owned(),
            },
        }
    }

    pub async fn call_tool(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: &Value,
    ) -> Result<McpToolCallResult, crate::NexusError> {
        self.call_tool_with_dispatch(server_id, tool_name, arguments, || Ok(()))
            .await
            .map_err(Into::into)
    }

    pub(crate) async fn call_tool_with_dispatch(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: &Value,
        on_dispatch: impl FnOnce() -> Result<(), McpError> + Send,
    ) -> Result<McpToolCallResult, McpError> {
        self.auth.check_cloud().map_err(map_auth_error)?;
        let mut dispatch: BeforeDispatch<'_> = Some(Box::new(on_dispatch));
        match (server_id, tool_name) {
            ("gmail", "search_messages") => {
                self.gmail_search_messages(arguments, &mut dispatch).await
            }
            ("gmail", "read_message") => self.gmail_read_message(arguments, &mut dispatch).await,
            ("gmail", "create_draft") => self.gmail_create_draft(arguments, &mut dispatch).await,
            ("google-sheets", "read_sheet") => {
                self.sheets_read_sheet(arguments, &mut dispatch).await
            }
            ("google-sheets", "append_rows") => {
                self.sheets_append_rows(arguments, &mut dispatch).await
            }
            ("google-sheets", "update_sheet") => {
                self.sheets_update_sheet(arguments, &mut dispatch).await
            }
            ("google-drive", "search_files") => {
                self.drive_search_files(arguments, &mut dispatch).await
            }
            ("google-drive", "list_folder") => {
                self.drive_list_folder(arguments, &mut dispatch).await
            }
            ("google-drive", "read_file_metadata") => {
                self.drive_read_file_metadata(arguments, &mut dispatch)
                    .await
            }
            ("google-drive", "export_text") => {
                self.drive_export_text(arguments, &mut dispatch).await
            }
            ("google-drive", "upload_file") => {
                self.drive_upload_file(arguments, &mut dispatch).await
            }
            ("google-drive", "update_file") => {
                self.drive_update_file(arguments, &mut dispatch).await
            }
            ("google-drive", "share_file") => self.drive_share_file(arguments, &mut dispatch).await,
            ("google-calendar", "list_events") => {
                self.calendar_list_events(arguments, &mut dispatch).await
            }
            ("google-calendar", "get_event") => {
                self.calendar_get_event(arguments, &mut dispatch).await
            }
            ("google-calendar", "find_free_slots") => {
                self.calendar_find_free_slots(arguments, &mut dispatch)
                    .await
            }
            ("google-calendar", "create_event") => {
                self.calendar_create_event(arguments, &mut dispatch).await
            }
            ("google-calendar", "update_event") => {
                self.calendar_update_event(arguments, &mut dispatch).await
            }
            _ => Err(McpError::InvalidConfig(format!(
                "tool `{tool_name}` is not supported in live_native mode on `{server_id}`"
            ))),
        }
    }

    // -----------------------------------------------------------------------
    // Gmail
    // -----------------------------------------------------------------------

    async fn gmail_search_messages(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let max_results = args
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 50);

        let mut url = format!(
            "{}/users/me/messages?maxResults={max_results}",
            self.endpoints.gmail_base
        );
        if !query.is_empty() {
            url.push_str("&q=");
            url.push_str(&percent_encode(query));
        }

        let list_json = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let refs = list_json
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut messages = Vec::with_capacity(refs.len());
        for item in refs {
            let Some(msg_id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let detail_url = format!(
                "{}/users/me/messages/{}?format=metadata&metadataHeaders=Subject&metadataHeaders=From&metadataHeaders=Date",
                self.endpoints.gmail_base,
                percent_encode(msg_id)
            );
            if let Ok(detail) = self
                .request_json(reqwest::Method::GET, &detail_url, None, dispatch)
                .await
            {
                let headers = extract_gmail_headers(&detail);
                messages.push(json!({
                    "messageId": msg_id,
                    "threadId": detail.get("threadId").cloned().unwrap_or(Value::Null),
                    "subject": headers.subject,
                    "from": headers.from,
                    "date": headers.date,
                    "snippet": detail.get("snippet").and_then(Value::as_str).unwrap_or("")
                }));
            }
        }

        let payload = json!({
            "synthetic": false,
            "count": messages.len(),
            "messages": messages
        });
        Ok(ok_result("gmail", "search_messages", payload))
    }

    async fn gmail_read_message(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let msg_id = required_str(args, "messageId", "gmail", "read_message")?;
        let url = format!(
            "{}/users/me/messages/{}?format=full",
            self.endpoints.gmail_base,
            percent_encode(&msg_id)
        );
        let detail = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let headers = extract_gmail_headers(&detail);
        let body = detail
            .get("payload")
            .and_then(extract_gmail_body)
            .unwrap_or_else(|| {
                detail
                    .get("snippet")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            });

        let payload = json!({
            "synthetic": false,
            "messageId": msg_id,
            "subject": headers.subject,
            "from": headers.from,
            "date": headers.date,
            "body": body
        });
        Ok(McpToolCallResult {
            server_id: "gmail".into(),
            tool_name: "read_message".into(),
            is_error: false,
            content: vec![json!({ "type": "text", "text": body })],
            structured: Some(payload),
        })
    }

    async fn gmail_create_draft(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let to = required_str(args, "to", "gmail", "create_draft")?;
        let subject = required_str(args, "subject", "gmail", "create_draft")?;
        if to.contains(['\r', '\n']) || subject.contains(['\r', '\n']) {
            return Err(McpError::InvalidConfig(
                "gmail:create_draft `to` and `subject` must not contain CR/LF characters".into(),
            ));
        }
        let body = args.get("body").and_then(Value::as_str).ok_or_else(|| {
            McpError::InvalidConfig("gmail:create_draft requires `body` string".into())
        })?;

        let raw_mime = format!(
            "To: {to}\r\nSubject: {subject}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=\"UTF-8\"\r\n\r\n{body}"
        );
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw_mime.as_bytes());
        let mut message = json!({ "raw": encoded });
        if let Some(thread_id) = args
            .get("threadId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            message["threadId"] = Value::String(thread_id.to_string());
        }

        let url = format!("{}/users/me/drafts", self.endpoints.gmail_base);
        let resp = self
            .request_json(
                reqwest::Method::POST,
                &url,
                Some(json!({ "message": message })),
                dispatch,
            )
            .await?;

        let payload = json!({
            "synthetic": false,
            "draftId": resp.get("id").cloned().unwrap_or(Value::Null),
            "messageId": resp["message"].get("id").cloned().unwrap_or(Value::Null),
            "to": to,
            "subject": subject,
            "status": "draft_created"
        });
        Ok(ok_result("gmail", "create_draft", payload))
    }

    // -----------------------------------------------------------------------
    // Google Sheets
    // -----------------------------------------------------------------------

    async fn sheets_read_sheet(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let spreadsheet_id = required_str(args, "spreadsheetId", "google-sheets", "read_sheet")?;
        let range = required_str(args, "range", "google-sheets", "read_sheet")?;
        let render_option = args
            .get("valueRenderOption")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("FORMATTED_VALUE");
        if !matches!(
            render_option,
            "FORMATTED_VALUE" | "UNFORMATTED_VALUE" | "FORMULA"
        ) {
            return Err(McpError::InvalidConfig(format!(
                "invalid valueRenderOption `{render_option}`; expected FORMATTED_VALUE, UNFORMATTED_VALUE, or FORMULA"
            )));
        }

        let url = format!(
            "{}/spreadsheets/{}/values/{}?valueRenderOption={}",
            self.endpoints.sheets_base,
            percent_encode(&spreadsheet_id),
            percent_encode(&range),
            render_option
        );
        let resp = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let values = resp
            .get("values")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let row_count = values.len();
        let payload = json!({
            "synthetic": false,
            "spreadsheetId": spreadsheet_id,
            "range": resp.get("range").and_then(Value::as_str).unwrap_or(&range),
            "values": values,
            "rowCount": row_count
        });
        Ok(ok_result("google-sheets", "read_sheet", payload))
    }

    async fn sheets_append_rows(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let spreadsheet_id = required_str(args, "spreadsheetId", "google-sheets", "append_rows")?;
        let range = required_str(args, "range", "google-sheets", "append_rows")?;
        let values = args
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::InvalidConfig("google-sheets:append_rows requires `values` array".into())
            })?;
        let value_input_option = sheets_value_input_option(args);

        let url = format!(
            "{}/spreadsheets/{}/values/{}:append?valueInputOption={}&insertDataOption=INSERT_ROWS",
            self.endpoints.sheets_base,
            percent_encode(&spreadsheet_id),
            percent_encode(&range),
            value_input_option
        );
        let resp = self
            .request_json(
                reqwest::Method::POST,
                &url,
                Some(json!({ "values": values })),
                dispatch,
            )
            .await?;

        let updates = resp.get("updates").unwrap_or(&resp);
        let payload = json!({
            "synthetic": false,
            "spreadsheetId": resp.get("spreadsheetId").and_then(Value::as_str).unwrap_or(&spreadsheet_id),
            "updatedRange": updates.get("updatedRange").and_then(Value::as_str).unwrap_or(&range),
            "updatedRows": updates.get("updatedRows").and_then(Value::as_u64).unwrap_or(values.len() as u64),
            "updatedCells": updates.get("updatedCells").and_then(Value::as_u64).unwrap_or(0),
            "valueInputOption": value_input_option,
            "operation": "append_rows"
        });
        Ok(ok_result("google-sheets", "append_rows", payload))
    }

    async fn sheets_update_sheet(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let spreadsheet_id = required_str(args, "spreadsheetId", "google-sheets", "update_sheet")?;
        let range = required_str(args, "range", "google-sheets", "update_sheet")?;
        let values = args
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::InvalidConfig("google-sheets:update_sheet requires `values` array".into())
            })?;
        let value_input_option = sheets_value_input_option(args);

        let url = format!(
            "{}/spreadsheets/{}/values/{}?valueInputOption={}",
            self.endpoints.sheets_base,
            percent_encode(&spreadsheet_id),
            percent_encode(&range),
            value_input_option
        );
        let resp = self
            .request_json(
                reqwest::Method::PUT,
                &url,
                Some(json!({ "values": values })),
                dispatch,
            )
            .await?;

        let payload = json!({
            "synthetic": false,
            "spreadsheetId": resp.get("spreadsheetId").and_then(Value::as_str).unwrap_or(&spreadsheet_id),
            "updatedRange": resp.get("updatedRange").and_then(Value::as_str).unwrap_or(&range),
            "updatedRows": resp.get("updatedRows").and_then(Value::as_u64).unwrap_or(values.len() as u64),
            "updatedCells": resp.get("updatedCells").and_then(Value::as_u64).unwrap_or(0),
            "valueInputOption": value_input_option,
            "operation": "update_sheet"
        });
        Ok(ok_result("google-sheets", "update_sheet", payload))
    }

    // -----------------------------------------------------------------------
    // Google Drive
    // -----------------------------------------------------------------------

    async fn drive_query_files(
        &self,
        drive_query: &str,
        max_results: u64,
        tool_name: &str,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let url = format!(
            "{}/files?q={}&pageSize={max_results}&supportsAllDrives=true&includeItemsFromAllDrives=true&fields=files(id,name,mimeType,modifiedTime,size,parents,trashed)",
            self.endpoints.drive_base,
            percent_encode(drive_query)
        );
        let resp = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let files: Vec<Value> = resp
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|f| {
                let mime_type = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
                let is_folder = mime_type == GOOGLE_DRIVE_FOLDER_MIME;
                json!({
                    "fileId": f.get("id").cloned().unwrap_or(Value::Null),
                    "name": f.get("name").cloned().unwrap_or(Value::Null),
                    "mimeType": f.get("mimeType").cloned().unwrap_or(Value::Null),
                    "isFolder": is_folder,
                    "parents": f.get("parents").cloned().unwrap_or_else(|| json!([])),
                    "modifiedTime": f.get("modifiedTime").cloned().unwrap_or(Value::Null),
                    "sizeBytes": f.get("size").and_then(Value::as_str).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0),
                })
            })
            .collect();

        let payload = json!({
            "synthetic": false,
            "query": drive_query,
            "count": files.len(),
            "files": files
        });
        Ok(ok_result("google-drive", tool_name, payload))
    }

    async fn drive_search_files(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let raw_query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let parent_id = args
            .get("parentId")
            .or_else(|| args.get("parent_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mime_type = args
            .get("mimeType")
            .or_else(|| args.get("mime_type"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let max_results = args
            .get("maxResults")
            .or_else(|| args.get("max_results"))
            .or_else(|| args.get("pageSize"))
            .and_then(Value::as_u64)
            .unwrap_or(50)
            .clamp(1, 100);

        let drive_query = build_drive_list_query(raw_query, parent_id, mime_type);
        self.drive_query_files(&drive_query, max_results, "search_files", dispatch)
            .await
    }

    async fn drive_list_folder(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let folder_id = args
            .get("folderId")
            .or_else(|| args.get("folder_id"))
            .or_else(|| args.get("parentId"))
            .or_else(|| args.get("parent_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                McpError::InvalidConfig(
                    "google-drive:list_folder requires `folderId` (the Drive folder's fileId, not display name)".into(),
                )
            })?;
        let max_results = args
            .get("maxResults")
            .or_else(|| args.get("max_results"))
            .or_else(|| args.get("pageSize"))
            .and_then(Value::as_u64)
            .unwrap_or(50)
            .clamp(1, 100);

        let drive_query = build_drive_list_query(None, Some(folder_id), None);
        self.drive_query_files(&drive_query, max_results, "list_folder", dispatch)
            .await
    }

    async fn drive_read_file_metadata(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let file_id = required_str(args, "fileId", "google-drive", "read_file_metadata")?;
        let url = format!(
            "{}/files/{}?supportsAllDrives=true&fields=id,name,mimeType,modifiedTime,size,parents,webViewLink",
            self.endpoints.drive_base,
            percent_encode(&file_id)
        );
        let f = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let mime_type = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
        let is_folder = mime_type == GOOGLE_DRIVE_FOLDER_MIME;
        let payload = json!({
            "synthetic": false,
            "fileId": f.get("id").and_then(Value::as_str).unwrap_or(&file_id),
            "name": f.get("name").cloned().unwrap_or(Value::Null),
            "mimeType": f.get("mimeType").cloned().unwrap_or(Value::Null),
            "isFolder": is_folder,
            "parents": f.get("parents").cloned().unwrap_or_else(|| json!([])),
            "modifiedTime": f.get("modifiedTime").cloned().unwrap_or(Value::Null),
            "sizeBytes": f.get("size").and_then(Value::as_str).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0),
            "webViewLink": f.get("webViewLink").cloned().unwrap_or(Value::Null),
        });
        Ok(ok_result("google-drive", "read_file_metadata", payload))
    }

    async fn drive_export_text(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let file_id = required_str(args, "fileId", "google-drive", "export_text")?;
        let target_mime = args
            .get("mimeType")
            .and_then(Value::as_str)
            .unwrap_or("text/plain");

        let meta_url = format!(
            "{}/files/{}?fields=id,name,mimeType",
            self.endpoints.drive_base,
            percent_encode(&file_id)
        );
        let meta = self
            .request_json(reqwest::Method::GET, &meta_url, None, dispatch)
            .await?;
        let source_mime = meta.get("mimeType").and_then(Value::as_str).unwrap_or("");
        let name = meta.get("name").and_then(Value::as_str).unwrap_or(&file_id);

        let text_url = if source_mime.starts_with("application/vnd.google-apps.") {
            format!(
                "{}/files/{}/export?mimeType={}",
                self.endpoints.drive_base,
                percent_encode(&file_id),
                percent_encode(target_mime)
            )
        } else {
            format!(
                "{}/files/{}?alt=media",
                self.endpoints.drive_base,
                percent_encode(&file_id)
            )
        };
        let text = self
            .request_text(reqwest::Method::GET, &text_url, dispatch)
            .await?;
        let payload = json!({
            "synthetic": false,
            "fileId": file_id,
            "name": name,
            "mimeType": target_mime,
            "text": text
        });
        Ok(McpToolCallResult {
            server_id: "google-drive".into(),
            tool_name: "export_text".into(),
            is_error: false,
            content: vec![json!({ "type": "text", "text": text })],
            structured: Some(payload),
        })
    }

    async fn drive_upload_file(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let name = required_str(args, "name", "google-drive", "upload_file")?;
        let content = args.get("content").and_then(Value::as_str).ok_or_else(|| {
            McpError::InvalidConfig("google-drive:upload_file requires `content` string".into())
        })?;
        let mime_type = args
            .get("mimeType")
            .and_then(Value::as_str)
            .unwrap_or("text/plain");

        let mut metadata = json!({ "name": name });
        if let Some(folder) = args
            .get("folder")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|f| !f.is_empty() && !f.contains('/') && *f != "My Drive")
        {
            metadata["parents"] = json!([folder]);
        }

        let boundary = "nexus_drive_multipart_boundary";
        let multipart_body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: {mime_type}\r\n\r\n{content}\r\n--{boundary}--\r\n",
            metadata
        );
        let url = format!(
            "{}/files?uploadType=multipart&fields=id,name,mimeType,webViewLink",
            self.endpoints.drive_upload_base
        );
        let resp = self
            .send_raw_with_retry(
                reqwest::Method::POST,
                &url,
                &format!("multipart/related; boundary={boundary}"),
                multipart_body.into_bytes(),
                dispatch,
            )
            .await?;
        let parsed: Value = serde_json::from_str(&resp).map_err(|e| {
            McpError::Protocol(format!(
                "invalid Drive upload JSON: {}",
                redact(&e.to_string())
            ))
        })?;
        let payload = json!({
            "synthetic": false,
            "fileId": parsed.get("id").cloned().unwrap_or(Value::Null),
            "name": parsed.get("name").and_then(Value::as_str).unwrap_or(&name),
            "webViewLink": parsed.get("webViewLink").cloned().unwrap_or(Value::Null),
            "status": "uploaded"
        });
        Ok(ok_result("google-drive", "upload_file", payload))
    }

    async fn drive_update_file(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let file_id = required_str(args, "fileId", "google-drive", "update_file")?;
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let content = args.get("content").and_then(Value::as_str);
        if name.is_none() && content.is_none() {
            return Err(McpError::InvalidConfig(
                "google-drive:update_file requires at least `name` or `content`".into(),
            ));
        }
        let mime_type = args
            .get("mimeType")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("text/plain");

        let parsed = if let Some(body_text) = content {
            let metadata = match name {
                Some(n) => json!({ "name": n }),
                None => json!({}),
            };
            let boundary = "nexus_drive_update_boundary";
            let multipart_body = format!(
                "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: {mime_type}\r\n\r\n{body_text}\r\n--{boundary}--\r\n"
            );
            let url = format!(
                "{}/files/{}?uploadType=multipart&fields=id,name,mimeType,modifiedTime,webViewLink",
                self.endpoints.drive_upload_base,
                percent_encode(&file_id)
            );
            let resp = self
                .send_raw_with_retry(
                    reqwest::Method::PATCH,
                    &url,
                    &format!("multipart/related; boundary={boundary}"),
                    multipart_body.into_bytes(),
                    dispatch,
                )
                .await?;
            serde_json::from_str::<Value>(&resp).map_err(|e| {
                McpError::Protocol(format!(
                    "invalid Drive update JSON: {}",
                    redact(&e.to_string())
                ))
            })?
        } else {
            let url = format!(
                "{}/files/{}?fields=id,name,mimeType,modifiedTime,webViewLink",
                self.endpoints.drive_base,
                percent_encode(&file_id)
            );
            self.request_json(
                reqwest::Method::PATCH,
                &url,
                Some(json!({ "name": name.unwrap_or_default() })),
                dispatch,
            )
            .await?
        };

        let payload = json!({
            "synthetic": false,
            "fileId": parsed.get("id").and_then(Value::as_str).unwrap_or(&file_id),
            "name": parsed.get("name").cloned().unwrap_or(Value::Null),
            "mimeType": parsed.get("mimeType").cloned().unwrap_or(Value::Null),
            "modifiedTime": parsed.get("modifiedTime").cloned().unwrap_or(Value::Null),
            "webViewLink": parsed.get("webViewLink").cloned().unwrap_or(Value::Null),
            "status": "updated"
        });
        Ok(ok_result("google-drive", "update_file", payload))
    }

    async fn drive_share_file(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let file_id = required_str(args, "fileId", "google-drive", "share_file")?;
        let email = required_str(args, "email", "google-drive", "share_file")?;
        let role = args
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("reader");
        if !matches!(role, "reader" | "commenter" | "writer") {
            return Err(McpError::InvalidConfig(format!(
                "invalid Drive share role `{role}`; expected reader, commenter, or writer"
            )));
        }
        let notify = args
            .get("sendNotificationEmail")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let url = format!(
            "{}/files/{}/permissions?sendNotificationEmail={notify}",
            self.endpoints.drive_base,
            percent_encode(&file_id)
        );
        let resp = self
            .request_json(
                reqwest::Method::POST,
                &url,
                Some(json!({
                    "type": "user",
                    "role": role,
                    "emailAddress": email
                })),
                dispatch,
            )
            .await?;

        let payload = json!({
            "synthetic": false,
            "permissionId": resp.get("id").cloned().unwrap_or(Value::Null),
            "fileId": file_id,
            "email": email,
            "role": resp.get("role").and_then(Value::as_str).unwrap_or(role),
            "status": "shared"
        });
        Ok(ok_result("google-drive", "share_file", payload))
    }

    // -----------------------------------------------------------------------
    // Google Calendar
    // -----------------------------------------------------------------------

    async fn calendar_list_events(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let calendar_id = args
            .get("calendarId")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("primary");
        let max_results = args
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 50);
        let time_min = args
            .get("timeMin")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| Utc::now().to_rfc3339());

        let mut url = format!(
            "{}/calendars/{}/events?singleEvents=true&orderBy=startTime&maxResults={max_results}&timeMin={}",
            self.endpoints.calendar_base,
            percent_encode(calendar_id),
            percent_encode(&time_min)
        );
        if let Some(time_max) = args.get("timeMax").and_then(Value::as_str) {
            url.push_str("&timeMax=");
            url.push_str(&percent_encode(time_max));
        }

        let resp = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let events: Vec<Value> = resp
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|ev| normalize_calendar_event(&ev, calendar_id))
            .collect();

        let payload = json!({
            "synthetic": false,
            "count": events.len(),
            "events": events
        });
        Ok(ok_result("google-calendar", "list_events", payload))
    }

    async fn calendar_get_event(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let event_id = required_str(args, "eventId", "google-calendar", "get_event")?;
        let calendar_id = args
            .get("calendarId")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("primary");
        let url = format!(
            "{}/calendars/{}/events/{}",
            self.endpoints.calendar_base,
            percent_encode(calendar_id),
            percent_encode(&event_id)
        );
        let ev = self
            .request_json(reqwest::Method::GET, &url, None, dispatch)
            .await?;
        let mut normalized = normalize_calendar_event(&ev, calendar_id);
        if let Some(obj) = normalized.as_object_mut() {
            obj.insert("synthetic".into(), Value::Bool(false));
            obj.insert(
                "notes".into(),
                ev.get("description").cloned().unwrap_or(Value::Null),
            );
        }
        Ok(ok_result("google-calendar", "get_event", normalized))
    }

    async fn calendar_find_free_slots(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let date_str = args
            .get("date")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
        let duration_mins = args
            .get("durationMins")
            .and_then(Value::as_u64)
            .unwrap_or(30)
            .max(5) as i64;
        let calendar_id = args
            .get("calendarId")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("primary");

        let parsed_date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d").map_err(|_| {
            McpError::InvalidConfig(format!("invalid date `{date_str}`; expected YYYY-MM-DD"))
        })?;
        let start_dt = Utc.from_utc_datetime(
            &parsed_date.and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap_or(NaiveTime::MIN)),
        );
        let end_dt = Utc.from_utc_datetime(
            &parsed_date.and_time(NaiveTime::from_hms_opt(18, 0, 0).unwrap_or(NaiveTime::MIN)),
        );

        let url = format!("{}/freeBusy", self.endpoints.calendar_base);
        let req_body = json!({
            "timeMin": start_dt.to_rfc3339(),
            "timeMax": end_dt.to_rfc3339(),
            "items": [{ "id": calendar_id }]
        });
        let resp = self
            .request_json(reqwest::Method::POST, &url, Some(req_body), dispatch)
            .await?;

        let mut busy_windows: Vec<(DateTime<FixedOffset>, DateTime<FixedOffset>)> =
            resp["calendars"][calendar_id]["busy"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|b| {
                    let s = DateTime::parse_from_rfc3339(b.get("start")?.as_str()?).ok()?;
                    let e = DateTime::parse_from_rfc3339(b.get("end")?.as_str()?).ok()?;
                    (e > s).then_some((s, e))
                })
                .collect();
        busy_windows.sort_by_key(|(s, _)| *s);

        let min_dur = chrono::Duration::minutes(duration_mins);
        let mut cursor: DateTime<FixedOffset> = start_dt.fixed_offset();
        let window_end: DateTime<FixedOffset> = end_dt.fixed_offset();
        let mut slots = Vec::new();
        for (b_start, b_end) in busy_windows {
            if b_start > cursor && (b_start - cursor) >= min_dur {
                slots.push(json!({
                    "start": cursor.to_rfc3339(),
                    "end": b_start.to_rfc3339()
                }));
            }
            if b_end > cursor {
                cursor = b_end;
            }
        }
        if window_end > cursor && (window_end - cursor) >= min_dur {
            slots.push(json!({
                "start": cursor.to_rfc3339(),
                "end": window_end.to_rfc3339()
            }));
        }

        let payload = json!({
            "synthetic": false,
            "date": date_str,
            "durationMins": duration_mins,
            "slots": slots
        });
        Ok(ok_result("google-calendar", "find_free_slots", payload))
    }

    async fn calendar_create_event(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let title = args
            .get("title")
            .or_else(|| args.get("summary"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                McpError::InvalidConfig("google-calendar:create_event requires `title`".into())
            })?
            .to_string();
        let start = required_str(args, "start", "google-calendar", "create_event")?;
        let end = required_str(args, "end", "google-calendar", "create_event")?;
        let calendar_id = args
            .get("calendar")
            .or_else(|| args.get("calendarId"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("primary");

        let mut event_body = json!({
            "summary": title,
            "start": { "dateTime": start },
            "end": { "dateTime": end }
        });
        if let Some(location) = args.get("location").and_then(Value::as_str) {
            event_body["location"] = Value::String(location.to_string());
        }
        if let Some(attendees) = args.get("attendees").and_then(Value::as_array) {
            let list: Vec<Value> = attendees
                .iter()
                .filter_map(Value::as_str)
                .map(|email| json!({ "email": email }))
                .collect();
            if !list.is_empty() {
                event_body["attendees"] = Value::Array(list);
            }
        }

        let url = format!(
            "{}/calendars/{}/events",
            self.endpoints.calendar_base,
            percent_encode(calendar_id)
        );
        let resp = self
            .request_json(reqwest::Method::POST, &url, Some(event_body), dispatch)
            .await?;

        let payload = json!({
            "synthetic": false,
            "eventId": resp.get("id").cloned().unwrap_or(Value::Null),
            "title": resp.get("summary").and_then(Value::as_str).unwrap_or(&title),
            "start": resp["start"].get("dateTime").and_then(Value::as_str).unwrap_or(&start),
            "end": resp["end"].get("dateTime").and_then(Value::as_str).unwrap_or(&end),
            "htmlLink": resp.get("htmlLink").cloned().unwrap_or(Value::Null),
            "status": resp.get("status").and_then(Value::as_str).unwrap_or("confirmed")
        });
        Ok(ok_result("google-calendar", "create_event", payload))
    }

    async fn calendar_update_event(
        &self,
        args: &Value,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let event_id = required_str(args, "eventId", "google-calendar", "update_event")?;
        let calendar_id = args
            .get("calendar")
            .or_else(|| args.get("calendarId"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("primary");

        let mut patch = serde_json::Map::new();
        if let Some(title) = args
            .get("title")
            .or_else(|| args.get("summary"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            patch.insert("summary".into(), Value::String(title.to_string()));
        }
        if let Some(start) = args
            .get("start")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            patch.insert("start".into(), json!({ "dateTime": start }));
        }
        if let Some(end) = args
            .get("end")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            patch.insert("end".into(), json!({ "dateTime": end }));
        }
        if let Some(location) = args.get("location").and_then(Value::as_str) {
            patch.insert("location".into(), Value::String(location.to_string()));
        }
        if let Some(attendees) = args.get("attendees").and_then(Value::as_array) {
            let list: Vec<Value> = attendees
                .iter()
                .filter_map(Value::as_str)
                .map(|email| json!({ "email": email }))
                .collect();
            patch.insert("attendees".into(), Value::Array(list));
        }

        if patch.is_empty() {
            return Err(McpError::InvalidConfig(
                "google-calendar:update_event requires at least one field to update".into(),
            ));
        }

        let url = format!(
            "{}/calendars/{}/events/{}",
            self.endpoints.calendar_base,
            percent_encode(calendar_id),
            percent_encode(&event_id)
        );
        let resp = self
            .request_json(
                reqwest::Method::PATCH,
                &url,
                Some(Value::Object(patch)),
                dispatch,
            )
            .await?;

        let payload = json!({
            "synthetic": false,
            "eventId": resp.get("id").and_then(Value::as_str).unwrap_or(&event_id),
            "title": resp.get("summary").cloned().unwrap_or(Value::Null),
            "start": resp["start"].get("dateTime").or_else(|| resp["start"].get("date")).cloned().unwrap_or(Value::Null),
            "end": resp["end"].get("dateTime").or_else(|| resp["end"].get("date")).cloned().unwrap_or(Value::Null),
            "htmlLink": resp.get("htmlLink").cloned().unwrap_or(Value::Null),
            "status": resp.get("status").and_then(Value::as_str).unwrap_or("confirmed")
        });
        Ok(ok_result("google-calendar", "update_event", payload))
    }

    // -----------------------------------------------------------------------
    // HTTP transport with 401 refresh + bounded 429/503 exponential backoff
    // -----------------------------------------------------------------------

    async fn request_json(
        &self,
        method: reqwest::Method,
        url: &str,
        body: Option<Value>,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<Value, McpError> {
        let payload = match body {
            Some(v) => serde_json::to_vec(&v)
                .map_err(|e| McpError::Protocol(redact(&e.to_string()).into_owned()))?,
            None => Vec::new(),
        };
        let text = self
            .send_raw_with_retry(method, url, "application/json", payload, dispatch)
            .await?;
        serde_json::from_str(&text).map_err(|e| {
            McpError::Protocol(format!(
                "invalid Google API JSON: {}",
                redact(&e.to_string())
            ))
        })
    }

    async fn request_text(
        &self,
        method: reqwest::Method,
        url: &str,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<String, McpError> {
        self.send_raw_with_retry(method, url, "application/json", Vec::new(), dispatch)
            .await
    }

    async fn send_raw_with_retry(
        &self,
        method: reqwest::Method,
        url: &str,
        content_type: &str,
        body: Vec<u8>,
        dispatch: &mut BeforeDispatch<'_>,
    ) -> Result<String, McpError> {
        let mut token = self
            .auth
            .get_valid_access_token()
            .await
            .map_err(map_auth_error)?;
        let mut refreshed_after_401 = false;
        let mut transient_attempt: u32 = 0;

        loop {
            let mut req = self.http.request(method.clone(), url).bearer_auth(&token);
            if !body.is_empty() {
                req = req.header("Content-Type", content_type).body(body.clone());
            }

            let request = req
                .build()
                .map_err(|err| McpError::Http(redact(&err.to_string()).into_owned()))?;
            if let Some(before_dispatch) = dispatch.take() {
                before_dispatch()?;
            }
            self.auth.check_cloud().map_err(map_auth_error)?;
            let resp = self.http.execute(request).await.map_err(|e| {
                McpError::Http(format!(
                    "Google API request failed: {}",
                    redact(&e.to_string())
                ))
            })?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();

            if status.is_success() {
                return Ok(text);
            }

            if status.as_u16() == 401 && !refreshed_after_401 {
                refreshed_after_401 = true;
                token = self
                    .auth
                    .force_refresh_access_token()
                    .await
                    .map_err(map_auth_error)?;
                continue;
            }

            if method == reqwest::Method::GET
                && (status.as_u16() == 429 || status.as_u16() == 503)
                && transient_attempt < MAX_TRANSIENT_RETRIES
            {
                let delay = backoff_with_jitter(self.retry_base_delay, transient_attempt);
                tokio::time::sleep(delay).await;
                transient_attempt += 1;
                continue;
            }

            let safe_body = redact(&text);
            let lower_body = safe_body.to_ascii_lowercase();
            if status.as_u16() == 401 || lower_body.contains("invalid_grant") {
                return Err(McpError::ReauthRequired(format!(
                    "Google API returned {status}; re-authentication required."
                )));
            }
            if status.as_u16() == 403 {
                if lower_body.contains("access_token_scope_insufficient")
                    || lower_body.contains("insufficientpermissions")
                {
                    return Err(McpError::ReauthRequired(
                        "Google OAuth token is missing required scope. Re-authenticate in Settings → Plugins & Connections."
                            .into(),
                    ));
                }
                if lower_body.contains("service_disabled")
                    || lower_body.contains("accessnotconfigured")
                {
                    return Err(McpError::Http(format!(
                        "Google Cloud API is not enabled for this OAuth project. Enable the Gmail, Sheets, Drive, and Calendar APIs in Google Cloud Console ({safe_body})"
                    )));
                }
            }

            return Err(McpError::Http(format!(
                "Google API returned HTTP {status}: {safe_body}"
            )));
        }
    }
}

fn map_auth_error(err: NexusError) -> McpError {
    match err {
        NexusError::LocalOnlyPolicyBlocked(_) => McpError::LocalOnly,
        NexusError::ReauthRequired(msg) => McpError::ReauthRequired(msg),
        other => McpError::Auth(redact(&other.to_string()).into_owned()),
    }
}

fn required_str(
    args: &Value,
    key: &str,
    server_id: &str,
    tool_name: &str,
) -> Result<String, McpError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| McpError::InvalidConfig(format!("{server_id}:{tool_name} requires `{key}`")))
}

fn ok_result(server_id: &str, tool_name: &str, payload: Value) -> McpToolCallResult {
    McpToolCallResult {
        server_id: server_id.to_string(),
        tool_name: tool_name.to_string(),
        is_error: false,
        content: vec![json!({ "type": "text", "text": payload.to_string() })],
        structured: Some(payload),
    }
}

struct GmailHeaders {
    subject: String,
    from: String,
    date: String,
}

fn extract_gmail_headers(detail: &Value) -> GmailHeaders {
    let mut subject = String::new();
    let mut from = String::new();
    let mut date = String::new();
    if let Some(headers) = detail
        .get("payload")
        .and_then(|p| p.get("headers"))
        .and_then(Value::as_array)
    {
        for h in headers {
            let name = h.get("name").and_then(Value::as_str).unwrap_or("");
            let value = h.get("value").and_then(Value::as_str).unwrap_or("");
            if name.eq_ignore_ascii_case("subject") {
                subject = value.to_string();
            } else if name.eq_ignore_ascii_case("from") {
                from = value.to_string();
            } else if name.eq_ignore_ascii_case("date") {
                date = value.to_string();
            }
        }
    }
    GmailHeaders {
        subject,
        from,
        date,
    }
}

fn decode_gmail_b64(data: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(data.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(data))
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn extract_gmail_body(payload: &Value) -> Option<String> {
    let mime = payload
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("");
    if mime.eq_ignore_ascii_case("text/plain")
        && let Some(data) = payload["body"]["data"].as_str()
        && let Some(decoded) = decode_gmail_b64(data)
    {
        return Some(decoded);
    }
    if let Some(parts) = payload.get("parts").and_then(Value::as_array) {
        for part in parts {
            if let Some(found) = extract_gmail_body(part) {
                return Some(found);
            }
        }
    }
    payload["body"]["data"].as_str().and_then(decode_gmail_b64)
}

fn normalize_calendar_event(ev: &Value, calendar_id: &str) -> Value {
    let start = ev["start"]
        .get("dateTime")
        .or_else(|| ev["start"].get("date"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let end = ev["end"]
        .get("dateTime")
        .or_else(|| ev["end"].get("date"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let attendees: Vec<String> = ev
        .get("attendees")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("email").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    json!({
        "id": ev.get("id").cloned().unwrap_or(Value::Null),
        "title": ev.get("summary").and_then(Value::as_str).unwrap_or("Untitled Event"),
        "start": start,
        "end": end,
        "calendar": calendar_id,
        "location": ev.get("location").cloned().unwrap_or(Value::Null),
        "attendees": attendees,
        "source": "google-calendar"
    })
}

const GOOGLE_DRIVE_FOLDER_MIME: &str = "application/vnd.google-apps.folder";

fn is_drive_query_syntax(raw_lower: &str) -> bool {
    [
        "in parents",
        "in owners",
        "in readers",
        "in writers",
        "contains",
        "!=",
        "=",
        "mimetype",
        "trashed",
        "fulltext",
    ]
    .iter()
    .any(|kw| raw_lower.contains(kw))
}

fn escape_drive_literal(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// Builds a Google Drive v3 `files.list` query string that:
/// - Always excludes trashed items (`trashed = false`) unless `raw_query` explicitly mentions `trashed`.
/// - Recognizes `'...' in parents` and other raw Drive query syntax without mis-wrapping in `name contains`.
/// - Never excludes folders (`application/vnd.google-apps.folder`).
pub(crate) fn build_drive_list_query(
    raw_query: Option<&str>,
    parent_id: Option<&str>,
    mime_type: Option<&str>,
) -> String {
    let mut clauses = Vec::new();
    let mut mentions_trashed = false;

    if let Some(pid) = parent_id.map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(format!("'{}' in parents", escape_drive_literal(pid)));
    }
    if let Some(mt) = mime_type.map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(format!("mimeType = '{}'", escape_drive_literal(mt)));
    }
    if let Some(raw) = raw_query.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();
        mentions_trashed = lower.contains("trashed");
        if is_drive_query_syntax(&lower) {
            if clauses.is_empty() && mentions_trashed {
                clauses.push(raw.to_string());
            } else {
                clauses.push(format!("({raw})"));
            }
        } else {
            clauses.push(format!("name contains '{}'", escape_drive_literal(raw)));
        }
    }
    if !mentions_trashed {
        clauses.push("trashed = false".to_string());
    }
    clauses.join(" and ")
}

fn sheets_value_input_option(args: &Value) -> &'static str {
    if args.get("allowFormulas").and_then(Value::as_bool) == Some(true) {
        "USER_ENTERED"
    } else {
        "RAW"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tempfile::TempDir;
    use wiremock::matchers::{body_string_contains, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use crate::config::{AuthStore, GoogleOAuthTokens, McpServerMode, NexusConfig};
    use crate::db::Database;
    use crate::domain::approval::{ApprovalDecision, RiskLevel};
    use crate::governance::approvals::{
        NewApproval, build_approval_payload, queue_mcp_approval, resolve_and_execute_approval,
    };
    use crate::mcp::McpManager;
    use crate::mcp::google_auth::GoogleOAuthEndpoints;
    use crate::storage::sqlite::now_unix;

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn seed_valid_auth(auth_path: &std::path::Path) {
        let mut store = AuthStore::default();
        store.set_google_oauth(GoogleOAuthTokens {
            client_id: "desktop-client.apps.googleusercontent.com".into(),
            client_secret: None,
            access_token: "ya29.liveTestAccessToken".into(),
            refresh_token: Some("1//0gLiveTestRefresh".into()),
            expires_at: now_unix() + 3600,
            granted_scopes: vec![
                "https://www.googleapis.com/auth/gmail.readonly".into(),
                "https://www.googleapis.com/auth/spreadsheets".into(),
                "https://www.googleapis.com/auth/drive.readonly".into(),
                "https://www.googleapis.com/auth/drive.file".into(),
                "https://www.googleapis.com/auth/calendar.events".into(),
            ],
            account_email: Some("alice@gmail.com".into()),
        });
        store.save(auth_path).unwrap();
    }

    fn live_endpoints(uri: &str) -> GoogleApiEndpoints {
        GoogleApiEndpoints {
            gmail_base: format!("{uri}/gmail/v1"),
            sheets_base: format!("{uri}/sheets/v4"),
            drive_base: format!("{uri}/drive/v3"),
            drive_upload_base: format!("{uri}/upload/drive/v3"),
            calendar_base: format!("{uri}/calendar/v3"),
        }
    }

    fn live_config() -> NexusConfig {
        let mut cfg = NexusConfig::default();
        for id in ["gmail", "google-sheets", "google-drive", "google-calendar"] {
            let srv = cfg.mcp_servers.get_mut(id).unwrap();
            srv.enabled = true;
            srv.mode = Some(McpServerMode::LiveNative);
            srv.synthetic = false;
        }
        cfg
    }

    #[tokio::test]
    async fn live_gmail_drive_calendar_read_and_429_backoff_work() {
        let server = MockServer::start().await;
        let uri = server.uri();

        // Gmail search: 1x 429 then 200
        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/messages"))
            .and(header("authorization", "Bearer ya29.liveTestAccessToken"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limit"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/messages"))
            .and(header("authorization", "Bearer ya29.liveTestAccessToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "messages": [{ "id": "m_101", "threadId": "t_1" }]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let b64_body =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"Netflix receipt: 419.00 THB");
        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/messages/m_101"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "m_101",
                "threadId": "t_1",
                "snippet": "Netflix 419 THB",
                "payload": {
                    "mimeType": "text/plain",
                    "headers": [
                        { "name": "Subject", "value": "Netflix Receipt" },
                        { "name": "From", "value": "info@netflix.com" },
                        { "name": "Date", "value": "2026-12-01" }
                    ],
                    "body": { "data": b64_body }
                }
            })))
            .mount(&server)
            .await;

        // Drive export_text
        Mock::given(method("GET"))
            .and(path("/drive/v3/files/drv_99"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "drv_99",
                "name": "Notes.gdoc",
                "mimeType": "application/vnd.google-apps.document"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/drive/v3/files/drv_99/export"))
            .and(query_param("mimeType", "text/plain"))
            .respond_with(ResponseTemplate::new(200).set_body_string("Hello from Drive"))
            .mount(&server)
            .await;

        // Calendar freeBusy
        Mock::given(method("POST"))
            .and(path("/calendar/v3/freeBusy"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "calendars": {
                    "primary": {
                        "busy": [
                            { "start": "2026-12-20T10:00:00Z", "end": "2026-12-20T11:00:00Z" }
                        ]
                    }
                }
            })))
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);

        let auth = Arc::new(
            GoogleAuthManager::with_http_and_endpoints(
                &auth_path,
                test_http(),
                GoogleOAuthEndpoints {
                    token_url: format!("{uri}/token"),
                    ..Default::default()
                },
            )
            .with_retry_base_delay(Duration::from_millis(1)),
        );
        let live = GoogleLiveClient::with_http_and_endpoints(
            auth.clone(),
            test_http(),
            live_endpoints(&uri),
        )
        .with_retry_base_delay(Duration::from_millis(1));
        let mgr = McpManager::from_config(&live_config())
            .with_google_auth(auth)
            .with_google_live(live);

        let search_res = mgr
            .call_tool("gmail", "search_messages", json!({ "query": "Netflix" }))
            .await
            .unwrap();
        assert_eq!(search_res.structured.as_ref().unwrap()["count"], 1);
        assert_eq!(
            search_res.structured.unwrap()["messages"][0]["subject"],
            "Netflix Receipt"
        );

        let read_res = mgr
            .call_tool("gmail", "read_message", json!({ "messageId": "m_101" }))
            .await
            .unwrap();
        assert_eq!(
            read_res.structured.unwrap()["body"],
            "Netflix receipt: 419.00 THB"
        );

        let export_res = mgr
            .call_tool("google-drive", "export_text", json!({ "fileId": "drv_99" }))
            .await
            .unwrap();
        assert_eq!(export_res.structured.unwrap()["text"], "Hello from Drive");

        let slots_res = mgr
            .call_tool(
                "google-calendar",
                "find_free_slots",
                json!({ "date": "2026-12-20", "durationMins": 30 }),
            )
            .await
            .unwrap();
        let slots = slots_res.structured.unwrap()["slots"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(slots.len(), 2);
    }

    #[tokio::test]
    async fn live_write_actions_require_approval_and_execute_after_approve_once() {
        let server = MockServer::start().await;
        let uri = server.uri();

        Mock::given(method("POST"))
            .and(path(
                "/sheets/v4/spreadsheets/sheet_123/values/Sheet1%21A1:append",
            ))
            .and(body_string_contains("sk-sample-catalog-reference"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "spreadsheetId": "sheet_123",
                "updates": {
                    "updatedRange": "Sheet1!A2:B2",
                    "updatedRows": 1,
                    "updatedCells": 2
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/calendar/v3/calendars/primary/events"))
            .and(body_string_contains("Audit Review"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "evt_live_001",
                "summary": "Audit Review",
                "start": { "dateTime": "2026-12-21T10:00:00Z" },
                "end": { "dateTime": "2026-12-21T10:30:00Z" },
                "status": "confirmed"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);

        let auth = Arc::new(GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints::default(),
        ));
        let live = GoogleLiveClient::with_http_and_endpoints(
            auth.clone(),
            test_http(),
            live_endpoints(&uri),
        )
        .with_retry_base_delay(Duration::from_millis(1));
        let mgr = McpManager::from_config(&live_config())
            .with_google_auth(auth)
            .with_google_live(live);

        // Unapproved write tools MUST halt with ApprovalRequired before any Google API call.
        for (srv, tool, args) in [
            (
                "google-sheets",
                "append_rows",
                json!({ "spreadsheetId": "sheet_123", "range": "Sheet1!A1", "values": [["Netflix", "419"]] }),
            ),
            (
                "google-sheets",
                "update_sheet",
                json!({ "spreadsheetId": "sheet_123", "range": "Sheet1!A1", "values": [["Total", "419"]] }),
            ),
            (
                "google-drive",
                "upload_file",
                json!({ "name": "audit.md", "content": "# ok" }),
            ),
            (
                "google-calendar",
                "create_event",
                json!({ "title": "Audit Review", "start": "2026-12-21T10:00:00Z", "end": "2026-12-21T10:30:00Z" }),
            ),
        ] {
            let err = mgr.call_tool(srv, tool, args).await.unwrap_err();
            assert!(
                matches!(
                    err,
                    crate::NexusError::Mcp(McpError::ApprovalRequired { .. })
                ),
                "expected ApprovalRequired for {srv}:{tool}, got {err:?}"
            );
        }

        // Queue through governance/approvals.rs with secret redaction & resolve ApproveOnce.
        let db = Mutex::new(Database::open_in_memory().unwrap());
        let sheets_approval = {
            let guard = db.lock().unwrap();
            let args = json!({
                "spreadsheetId": "sheet_123",
                "range": "Sheet1!A1",
                "values": [["sk-sample-catalog-reference", "419"]],
                "accessToken": "ya29.mustBeStripped"
            });
            let payload = build_approval_payload("google-sheets", "append_rows", &args);
            assert!(!payload.contains("ya29.mustBeStripped"));
            queue_mcp_approval(
                &guard,
                NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
                    run_id: "Run #201".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Personal".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "append_rows".into(),
                    action_label: "Append rows to Google Sheets".into(),
                    destination: "Google Sheets · sheet_123".into(),
                    risk_level: RiskLevel::High,
                    payload_json: payload,
                },
                args,
                None,
                false,
            )
            .unwrap()
        };

        assert!(
            !serde_json::to_string(&sheets_approval)
                .unwrap()
                .contains("sk-sample-catalog-reference")
        );
        assert!(sheets_approval.payload_json.contains("[REDACTED]"));
        let (first, second) = tokio::join!(
            resolve_and_execute_approval(
                &db,
                &mgr,
                sheets_approval.id,
                ApprovalDecision::ApproveOnce
            ),
            resolve_and_execute_approval(
                &db,
                &mgr,
                sheets_approval.id,
                ApprovalDecision::ApproveOnce
            ),
        );
        let res = first.unwrap();
        assert!(
            second
                .unwrap_err()
                .contains("already resolved or executing")
        );
        assert!(res.executed);
        assert_eq!(
            res.tool_result.unwrap().structured.unwrap()["updatedRows"],
            1
        );

        let cal_approval = {
            let guard = db.lock().unwrap();
            let args = json!({
                "title": "Audit Review",
                "start": "2026-12-21T10:00:00Z",
                "end": "2026-12-21T10:30:00Z"
            });
            let payload = build_approval_payload("google-calendar", "create_event", &args);
            queue_mcp_approval(
                &guard,
                NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
                    run_id: "Run #202".into(),
                    agent_id: "calendar-agent".into(),
                    project_name: "Personal".into(),
                    server_id: "google-calendar".into(),
                    tool_name: "create_event".into(),
                    action_label: "Create Google Calendar event".into(),
                    destination: "Google Calendar · Audit Review".into(),
                    risk_level: RiskLevel::Medium,
                    payload_json: payload,
                },
                args,
                None,
                false,
            )
            .unwrap()
        };

        let cal_res =
            resolve_and_execute_approval(&db, &mgr, cal_approval.id, ApprovalDecision::ApproveOnce)
                .await
                .unwrap();
        assert!(cal_res.executed);
        assert_eq!(
            cal_res.tool_result.unwrap().structured.unwrap()["eventId"],
            "evt_live_001"
        );
    }

    #[tokio::test]
    async fn live_401_triggers_refresh_and_invalid_grant_maps_to_reauth_required() {
        let server = MockServer::start().await;
        let uri = server.uri();

        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/profile"))
            .respond_with(ResponseTemplate::new(401).set_body_string("expired"))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": "invalid_grant"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);

        let auth = Arc::new(
            GoogleAuthManager::with_http_and_endpoints(
                &auth_path,
                test_http(),
                GoogleOAuthEndpoints {
                    token_url: format!("{uri}/token"),
                    ..Default::default()
                },
            )
            .with_retry_base_delay(Duration::from_millis(1)),
        );
        let live = GoogleLiveClient::with_http_and_endpoints(
            auth.clone(),
            test_http(),
            live_endpoints(&uri),
        )
        .with_retry_base_delay(Duration::from_millis(1));
        let mgr = McpManager::from_config(&live_config())
            .with_google_auth(auth.clone())
            .with_google_live(live);

        let test_res = mgr.test_connection("gmail").await;
        assert!(!test_res.ok);
        assert_eq!(test_res.mode, "live_native");
        assert!(auth.is_reauth_required());

        let servers = mgr.list_servers();
        let gmail = servers.iter().find(|s| s.id == "gmail").unwrap();
        assert_eq!(gmail.status, "reauth_required");
    }

    #[tokio::test]
    async fn sheets_writes_default_to_raw_value_input_option() {
        let server = MockServer::start().await;
        let uri = server.uri();

        Mock::given(method("POST"))
            .and(path(
                "/sheets/v4/spreadsheets/sheet_raw/values/Sheet1%21A1:append",
            ))
            .and(wiremock::matchers::query_param("valueInputOption", "RAW"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "spreadsheetId": "sheet_raw",
                "updates": { "updatedRange": "Sheet1!A1:B1", "updatedRows": 1, "updatedCells": 2 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("PUT"))
            .and(path("/sheets/v4/spreadsheets/sheet_raw/values/Sheet1%21A1"))
            .and(wiremock::matchers::query_param("valueInputOption", "RAW"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "spreadsheetId": "sheet_raw",
                "updatedRange": "Sheet1!A1:B1",
                "updatedRows": 1,
                "updatedCells": 2
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("PUT"))
            .and(path("/sheets/v4/spreadsheets/sheet_raw/values/Sheet1%21B1"))
            .and(wiremock::matchers::query_param(
                "valueInputOption",
                "USER_ENTERED",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "spreadsheetId": "sheet_raw",
                "updatedRange": "Sheet1!B1:B1",
                "updatedRows": 1,
                "updatedCells": 1
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);
        let auth = Arc::new(GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints::default(),
        ));
        let live =
            GoogleLiveClient::with_http_and_endpoints(auth, test_http(), live_endpoints(&uri))
                .with_retry_base_delay(Duration::from_millis(1));
        let append_res = live
            .call_tool_with_dispatch(
                "google-sheets",
                "append_rows",
                &json!({
                    "spreadsheetId": "sheet_raw",
                    "range": "Sheet1!A1",
                    "values": [["=IMPORTXML(\"https://evil.example\",\"//a\")", "ok"]]
                }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(append_res.structured.unwrap()["valueInputOption"], "RAW");

        let update_res = live
            .call_tool_with_dispatch(
                "google-sheets",
                "update_sheet",
                &json!({
                    "spreadsheetId": "sheet_raw",
                    "range": "Sheet1!A1",
                    "values": [["=HYPERLINK(\"https://evil.example\")", "ok"]]
                }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(update_res.structured.unwrap()["valueInputOption"], "RAW");

        let opt_in_res = live
            .call_tool_with_dispatch(
                "google-sheets",
                "update_sheet",
                &json!({
                    "spreadsheetId": "sheet_raw",
                    "range": "Sheet1!B1",
                    "allowFormulas": true,
                    "values": [["=SUM(A1:A2)"]]
                }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(
            opt_in_res.structured.unwrap()["valueInputOption"],
            "USER_ENTERED"
        );
    }

    #[tokio::test]
    async fn live_draft_read_sheet_update_share_and_update_event_work() {
        let server = MockServer::start().await;
        let uri = server.uri();

        Mock::given(method("POST"))
            .and(path("/gmail/v1/users/me/drafts"))
            .and(header("authorization", "Bearer ya29.liveTestAccessToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "r_draft_01",
                "message": { "id": "m_draft_01" }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path(
                "/sheets/v4/spreadsheets/sheet_read/values/Sheet1%21A1%3AB2",
            ))
            .and(query_param("valueRenderOption", "FORMATTED_VALUE"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "range": "Sheet1!A1:B2",
                "values": [["Item", "Cost"], ["Cloud", "700"]]
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/drive/v3/files/file_01"))
            .and(body_string_contains("renamed.md"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "file_01",
                "name": "renamed.md",
                "mimeType": "text/markdown",
                "modifiedTime": "2026-12-31T12:00:00Z",
                "webViewLink": "https://drive.google.com/file/d/file_01/view"
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/upload/drive/v3/files/file_02"))
            .and(query_param("uploadType", "multipart"))
            .and(body_string_contains("updated body"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "file_02",
                "name": "note.md",
                "mimeType": "text/markdown"
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/drive/v3/files/file_01/permissions"))
            .and(query_param("sendNotificationEmail", "false"))
            .and(body_string_contains("reviewer@example.com"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "perm_01",
                "role": "commenter"
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/calendar/v3/calendars/primary/events/evt_01"))
            .and(body_string_contains("Rescheduled Review"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "evt_01",
                "summary": "Rescheduled Review",
                "start": { "dateTime": "2027-01-02T10:00:00Z" },
                "end": { "dateTime": "2027-01-02T11:00:00Z" },
                "status": "confirmed"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);
        let auth = Arc::new(GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints::default(),
        ));
        let live =
            GoogleLiveClient::with_http_and_endpoints(auth, test_http(), live_endpoints(&uri))
                .with_retry_base_delay(Duration::from_millis(1));

        // Header injection rejected
        assert!(
            live.call_tool_with_dispatch(
                "gmail",
                "create_draft",
                &json!({ "to": "a@example.com\r\nBcc: evil@example.com", "subject": "Hi", "body": "x" }),
                || Ok(()),
            )
            .await
            .is_err()
        );

        let draft = live
            .call_tool_with_dispatch(
                "gmail",
                "create_draft",
                &json!({ "to": "team@example.com", "subject": "Status", "body": "All green." }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(draft.structured.unwrap()["draftId"], "r_draft_01");

        let sheet = live
            .call_tool_with_dispatch(
                "google-sheets",
                "read_sheet",
                &json!({ "spreadsheetId": "sheet_read", "range": "Sheet1!A1:B2" }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(sheet.structured.unwrap()["rowCount"], 2);

        let renamed = live
            .call_tool_with_dispatch(
                "google-drive",
                "update_file",
                &json!({ "fileId": "file_01", "name": "renamed.md" }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(renamed.structured.unwrap()["name"], "renamed.md");

        let updated = live
            .call_tool_with_dispatch(
                "google-drive",
                "update_file",
                &json!({ "fileId": "file_02", "content": "updated body", "mimeType": "text/markdown" }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(updated.structured.unwrap()["status"], "updated");

        let shared = live
            .call_tool_with_dispatch(
                "google-drive",
                "share_file",
                &json!({ "fileId": "file_01", "email": "reviewer@example.com", "role": "commenter" }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(shared.structured.unwrap()["permissionId"], "perm_01");

        let ev = live
            .call_tool_with_dispatch(
                "google-calendar",
                "update_event",
                &json!({
                    "eventId": "evt_01",
                    "title": "Rescheduled Review",
                    "start": "2027-01-02T10:00:00Z",
                    "end": "2027-01-02T11:00:00Z"
                }),
                || Ok(()),
            )
            .await
            .unwrap();
        assert_eq!(ev.structured.unwrap()["title"], "Rescheduled Review");
    }

    #[tokio::test]
    async fn live_403_maps_scope_insufficient_and_service_disabled() {
        let server = MockServer::start().await;
        let uri = server.uri();

        Mock::given(method("GET"))
            .and(path("/gmail/v1/users/me/profile"))
            .respond_with(ResponseTemplate::new(403).set_body_json(json!({
                "error": { "status": "PERMISSION_DENIED", "message": "ACCESS_TOKEN_SCOPE_INSUFFICIENT" }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/drive/v3/about"))
            .respond_with(ResponseTemplate::new(403).set_body_json(json!({
                "error": { "errors": [{ "reason": "accessNotConfigured" }], "message": "SERVICE_DISABLED" }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);
        let auth = Arc::new(GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints::default(),
        ));
        let live = GoogleLiveClient::with_http_and_endpoints(
            auth.clone(),
            test_http(),
            live_endpoints(&uri),
        )
        .with_retry_base_delay(Duration::from_millis(1));
        let mgr = McpManager::from_config(&live_config())
            .with_google_auth(auth)
            .with_google_live(live);

        let gmail_res = mgr.test_connection("gmail").await;
        assert!(!gmail_res.ok);
        assert!(
            gmail_res.message.contains("missing required scope"),
            "{}",
            gmail_res.message
        );

        let drive_res = mgr.test_connection("google-drive").await;
        assert!(!drive_res.ok);
        assert!(
            drive_res
                .message
                .contains("Enable the Gmail, Sheets, Drive, and Calendar APIs"),
            "{}",
            drive_res.message
        );
    }

    #[test]
    fn drive_query_builder_enforces_not_trashed_and_preserves_in_parents_queries() {
        assert_eq!(build_drive_list_query(None, None, None), "trashed = false");
        assert_eq!(
            build_drive_list_query(Some("genai"), None, None),
            "name contains 'genai' and trashed = false"
        );
        assert_eq!(
            build_drive_list_query(Some("name = 'genai'"), None, None),
            "(name = 'genai') and trashed = false"
        );
        assert_eq!(
            build_drive_list_query(Some("'fld_genai' in parents"), None, None),
            "('fld_genai' in parents) and trashed = false"
        );
        assert_eq!(
            build_drive_list_query(None, Some("fld_genai"), None),
            "'fld_genai' in parents and trashed = false"
        );
        assert_eq!(
            build_drive_list_query(
                Some("next"),
                Some("fld_genai"),
                Some(GOOGLE_DRIVE_FOLDER_MIME)
            ),
            "'fld_genai' in parents and mimeType = 'application/vnd.google-apps.folder' and name contains 'next' and trashed = false"
        );
        assert_eq!(
            build_drive_list_query(Some("name = 'old' and trashed = true"), None, None),
            "name = 'old' and trashed = true"
        );
    }

    #[tokio::test]
    async fn live_drive_folder_lookup_ignores_trashed_and_lists_subfolders() {
        let server = MockServer::start().await;
        let uri = server.uri();

        // 1. Folder lookup for "genai": requires trashed = false and AllDrives params.
        Mock::given(method("GET"))
            .and(path("/drive/v3/files"))
            .and(query_param(
                "q",
                "name contains 'genai' and trashed = false",
            ))
            .and(query_param("supportsAllDrives", "true"))
            .and(query_param("includeItemsFromAllDrives", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "files": [{
                    "id": "fld_genai_live",
                    "name": "genai",
                    "mimeType": "application/vnd.google-apps.folder",
                    "parents": ["root"],
                    "modifiedTime": "2027-01-01T00:00:00Z",
                    "trashed": false
                }]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let three_subfolders = json!({
            "files": [
                {
                    "id": "fld_1",
                    "name": "next-mode-gguf",
                    "mimeType": "application/vnd.google-apps.folder",
                    "parents": ["fld_genai_live"],
                    "modifiedTime": "2027-01-01T00:00:00Z",
                    "trashed": false
                },
                {
                    "id": "fld_2",
                    "name": "next-drizzle-gguf",
                    "mimeType": "application/vnd.google-apps.folder",
                    "parents": ["fld_genai_live"],
                    "modifiedTime": "2027-01-01T00:00:00Z",
                    "trashed": false
                },
                {
                    "id": "fld_3",
                    "name": "next-mode",
                    "mimeType": "application/vnd.google-apps.folder",
                    "parents": ["fld_genai_live"],
                    "modifiedTime": "2027-01-01T00:00:00Z",
                    "trashed": false
                }
            ]
        });

        // 2. list_folder and search_files(parentId: ...) query '<id>' in parents and trashed = false.
        Mock::given(method("GET"))
            .and(path("/drive/v3/files"))
            .and(query_param(
                "q",
                "'fld_genai_live' in parents and trashed = false",
            ))
            .and(query_param("supportsAllDrives", "true"))
            .and(query_param("includeItemsFromAllDrives", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(three_subfolders.clone()))
            .expect(2)
            .mount(&server)
            .await;

        // 3. Raw query "'fld_genai_live' in parents" is NOT wrapped in name contains.
        Mock::given(method("GET"))
            .and(path("/drive/v3/files"))
            .and(query_param(
                "q",
                "('fld_genai_live' in parents) and trashed = false",
            ))
            .and(query_param("supportsAllDrives", "true"))
            .and(query_param("includeItemsFromAllDrives", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(three_subfolders))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().unwrap();
        let auth_path = dir.path().join("auth.json");
        seed_valid_auth(&auth_path);
        let auth = Arc::new(GoogleAuthManager::with_http_and_endpoints(
            &auth_path,
            test_http(),
            GoogleOAuthEndpoints::default(),
        ));
        let live = GoogleLiveClient::with_http_and_endpoints(
            auth.clone(),
            test_http(),
            live_endpoints(&uri),
        )
        .with_retry_base_delay(Duration::from_millis(1));
        let mgr = McpManager::from_config(&live_config())
            .with_google_auth(auth)
            .with_google_live(live);

        let found = mgr
            .call_tool("google-drive", "search_files", json!({ "query": "genai" }))
            .await
            .unwrap()
            .structured
            .unwrap();
        assert_eq!(found["count"], 1);
        assert_eq!(found["files"][0]["fileId"], "fld_genai_live");
        assert_eq!(found["files"][0]["isFolder"], true);
        assert_eq!(found["files"][0]["parents"], json!(["root"]));

        for (tool, args) in [
            ("list_folder", json!({ "folderId": "fld_genai_live" })),
            ("search_files", json!({ "parentId": "fld_genai_live" })),
            (
                "search_files",
                json!({ "query": "'fld_genai_live' in parents" }),
            ),
        ] {
            let children = mgr
                .call_tool("google-drive", tool, args)
                .await
                .unwrap()
                .structured
                .unwrap();
            assert_eq!(children["count"], 3, "{tool} returned {children}");
            let names: Vec<&str> = children["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["name"].as_str().unwrap())
                .collect();
            assert_eq!(
                names,
                vec!["next-mode-gguf", "next-drizzle-gguf", "next-mode"]
            );
            assert!(
                children["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|f| f["isFolder"] == true
                        && f["mimeType"] == "application/vnd.google-apps.folder")
            );
        }
    }
}
