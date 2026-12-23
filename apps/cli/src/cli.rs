use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "nexus",
    version,
    about = "NEXUS headless terminal client — Personal AI OS & Governed Agent Control Plane"
)]
pub struct Cli {
    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Show config path, runtime health, Ollama/cloud provider status, pending approvals, and active worktrees
    Status,
    /// Display monthly OpenAI ($40) and Gemini ($10) usage, remaining USD, percentage, and auto-downgrade status
    Budget,
    /// Run a single turn or agentic flow directly from the terminal
    Chat(ChatArgs),
    /// Search or reindex the Personal Brain (sqlite-vec + FTS5 hybrid memory)
    Brain(BrainArgs),
    /// List configured agents or detect installed external coding agent CLIs
    Agents(AgentsArgs),
    /// Review and resolve Governed Autonomy approvals headlessly
    Approvals(ApprovalsArgs),
    /// Connect or inspect Google Workspace OAuth 2.0 PKCE credentials headlessly
    Auth(AuthArgs),
    /// Trigger Global Emergency Stop (cancel running tasks and notify active bridge if running)
    Stop,
    /// Run cross-platform NEXUS system diagnostics (exit code 1 on any failure)
    Doctor,
    /// Start headless NEXUS Server remote worker HTTP/SSE listener
    Serve(ServeArgs),
    /// Inspect Docker / Podman container sandbox readiness
    Sandbox(SandboxArgs),
    /// Generate images or Asset Variants headlessly using a Generative Agent
    Generate(GenerateArgs),
    /// Query or export the redacted governance audit log
    Audit(AuditArgs),
    /// List tasks filtered by project, sprint, or status
    Tasks(TasksArgs),
    /// Create, list, or restore verified local NEXUS backups
    Backup(BackupArgs),
    /// Export portable, human-readable personal data (zero credentials)
    Export(ExportArgs),
}

#[derive(Debug, Args)]
pub struct BackupArgs {
    #[command(subcommand)]
    pub command: BackupCommand,
}

#[derive(Debug, Subcommand)]
pub enum BackupCommand {
    /// Create a verified local backup archive (excludes auth.json)
    Create {
        /// Optional output archive path
        #[arg(long)]
        out: Option<String>,
    },
    /// List available local backup archives
    List,
    /// Safely inspect, snapshot, and restore a backup archive (preserves auth.json)
    Restore {
        /// Path to backup .zip archive
        archive_path: String,
        /// Required explicit confirmation flag to overwrite local Brain/Agents/DB
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Output zip path for portable personal data export
    #[arg(long)]
    pub out: String,
}

#[derive(Debug, Args)]
pub struct AuditArgs {
    #[command(subcommand)]
    pub command: AuditCommand,
}

#[derive(Debug, Subcommand)]
pub enum AuditCommand {
    /// List recent structured audit log entries
    List {
        /// Filter by agent ID or actor
        #[arg(long)]
        agent: Option<String>,
        /// Filter by outcome (e.g. allowed, approved_once, approved_scoped, denied, revoked)
        #[arg(long)]
        outcome: Option<String>,
        /// Maximum entries to return
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Export redacted audit log entries to JSON or CSV
    Export {
        /// Output format (`json` or `csv`)
        #[arg(long, default_value = "json")]
        format: String,
        /// Destination file path
        #[arg(long)]
        out: String,
    },
}

#[derive(Debug, Args)]
pub struct TasksArgs {
    #[command(subcommand)]
    pub command: TasksCommand,
}

#[derive(Debug, Subcommand)]
pub enum TasksCommand {
    /// List tasks with optional project, sprint, and status filters
    List {
        /// Filter by project ID
        #[arg(long)]
        project: Option<String>,
        /// Filter by sprint ID (or `backlog` for unassigned tasks)
        #[arg(long)]
        sprint: Option<String>,
        /// Filter by status (todo, in_progress, blocked, in_review, done)
        #[arg(long)]
        status: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FidelityArg {
    Strict,
    Balanced,
    Creative,
}

#[derive(Debug, Args)]
pub struct GenerateArgs {
    /// Generation prompt
    pub prompt: String,
    /// Generative Agent ID (e.g. pixel-gen-style)
    #[arg(long)]
    pub agent: String,
    /// Optional local reference image path(s) (PNG, JPEG, WebP)
    #[arg(long)]
    pub reference: Vec<String>,
    /// Number of asset variants to generate (1..=6)
    #[arg(long)]
    pub variants: Option<u8>,
    /// Style fidelity mode (`strict`, `balanced`, `creative`)
    #[arg(long, value_enum)]
    pub fidelity: Option<FidelityArg>,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Host IP/interface to bind (defaults to 127.0.0.1 for safety)
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    /// TCP port to listen on
    #[arg(long, default_value_t = 7420)]
    pub port: u16,
    /// Path to a private (0600 on Unix) file containing the nxr_* bearer token
    #[arg(long)]
    pub token_file: Option<String>,
    /// Deprecated: explicit bearer token flag (prefer NEXUS_REMOTE_TOKEN or --token-file)
    #[arg(long)]
    pub token: Option<String>,
    /// Path to PEM TLS certificate chain for native HTTPS (requires --tls-key)
    #[arg(long)]
    pub tls_cert: Option<String>,
    /// Path to PEM TLS private key for native HTTPS (requires --tls-cert)
    #[arg(long)]
    pub tls_key: Option<String>,
    /// Explicitly acknowledge binding a non-loopback interface without native TLS
    #[arg(long)]
    pub bind_non_loopback: bool,
    /// Explicitly allow plaintext HTTP behind a TLS-terminating reverse proxy (requires --bind-non-loopback)
    #[arg(long)]
    pub allow_insecure_remote_behind_proxy: bool,
}

#[derive(Debug, Args)]
pub struct SandboxArgs {
    #[command(subcommand)]
    pub command: SandboxCommand,
}

#[derive(Debug, Subcommand)]
pub enum SandboxCommand {
    /// Check Docker / Podman binary availability and daemon responsiveness
    Check,
}

#[derive(Debug, Args)]
pub struct ChatArgs {
    /// Prompt text to send to NEXUS or the selected agent
    pub prompt: String,
    /// Optional agent ID (e.g. my-subscription, pixel-gen-style)
    #[arg(long)]
    pub agent: Option<String>,
    /// Skip automatic routing when no agent is specified
    #[arg(long)]
    pub no_auto_route: bool,
    /// Registered project for an External Agent
    #[arg(long)]
    pub project: Option<String>,
    /// Optional explicit model override (`provider/model`)
    #[arg(long)]
    pub model: Option<String>,
    /// Strictly block outbound cloud requests and route to local Ollama only
    #[arg(long)]
    pub local_only: bool,
    /// Temporary chat mode (do not persist messages to SQLite)
    #[arg(long)]
    pub temp: bool,
}

#[derive(Debug, Args)]
pub struct BrainArgs {
    #[command(subcommand)]
    pub command: BrainCommand,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum BrainScopeArg {
    Personal,
    Agents,
    Projects,
}

#[derive(Debug, Subcommand)]
pub enum BrainCommand {
    /// Run sqlite-vec + FTS5 hybrid semantic search over Personal Brain Markdown files
    Search {
        /// Search query
        query: String,
        /// Optional scope filter
        #[arg(long, value_enum)]
        scope: Option<BrainScopeArg>,
        /// Maximum number of ranked results to return
        #[arg(long, default_value_t = 5)]
        top_k: usize,
    },
    /// Rebuild the Personal Brain hybrid search index
    Reindex,
}

#[derive(Debug, Args)]
pub struct AgentsArgs {
    #[command(subcommand)]
    pub command: AgentsCommand,
}

#[derive(Debug, Subcommand)]
pub enum AgentsCommand {
    /// List configured Native, External, and Generative agents
    List,
    /// Reconcile agent routing metadata and fill missing vectors
    Reindex {
        #[arg(long)]
        local_only: bool,
    },
    /// Preview candidate retrieval and decision scores without running an agent
    Route {
        prompt: String,
        #[arg(long)]
        local_only: bool,
    },
    /// Detect installed external agent CLIs (codex, claude, antigravity)
    Detect {
        /// Show detailed pre-flight diagnostics (binary path, permissions, latency, remediation hints)
        #[arg(short, long)]
        verbose: bool,
    },
}

#[derive(Debug, Args)]
pub struct ApprovalsArgs {
    #[command(subcommand)]
    pub command: ApprovalsCommand,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum WorktreeStrategyArg {
    #[value(name = "keep_branch")]
    KeepBranch,
    #[value(name = "apply_patch")]
    ApplyPatch,
}

#[derive(Debug, Subcommand)]
pub enum ApprovalsCommand {
    /// List pending or historical approval requests
    List {
        /// Filter by status (`pending`, `history`, or `all`)
        #[arg(long, default_value = "pending")]
        status: String,
        /// Filter by origin (`autonomous`, `chat_inline`, or `all`)
        #[arg(long, default_value = "all")]
        origin: String,
    },
    /// Inspect an approval's redacted Data Preview or Git Diff
    Show {
        /// Approval ID
        id: i64,
    },
    /// Approve and execute a pending approval
    Approve {
        /// Approval ID
        id: i64,
        /// Git worktree strategy when approving a local code diff
        #[arg(long, value_enum)]
        strategy: Option<WorktreeStrategyArg>,
        /// Create a scoped approval for the exact action and destination
        #[arg(long)]
        scoped: bool,
        /// Maximum number of future uses for this scoped approval
        #[arg(long, requires = "scoped")]
        max_uses: Option<i64>,
        /// Future RFC3339 expiration for this scoped approval
        #[arg(long, requires = "scoped")]
        expires_at: Option<String>,
    },
    /// Deny a pending approval without executing it
    Deny {
        /// Approval ID
        id: i64,
    },
    /// Manage scoped approval rules
    Scopes(ScopesArgs),
}

#[derive(Debug, Args)]
pub struct ScopesArgs {
    #[command(subcommand)]
    pub command: ScopesCommand,
}

#[derive(Debug, Subcommand)]
pub enum ScopesCommand {
    /// List active (or all) scoped approval rules
    List {
        /// Include revoked and exhausted rules
        #[arg(long)]
        all: bool,
    },
    /// Revoke a specific scoped approval rule by ID
    Revoke {
        /// Scoped approval rule ID
        id: String,
    },
    /// Revoke all active scoped approval rules
    RevokeAll,
}

#[derive(Debug, Args)]
pub struct AuthArgs {
    #[command(subcommand)]
    pub command: AuthCommand,
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Start Google OAuth 2.0 PKCE loopback authentication
    Google {
        /// Google OAuth Desktop Client ID (or set NEXUS_GOOGLE_CLIENT_ID)
        #[arg(long)]
        client_id: Option<String>,
        /// Optional Google OAuth Client Secret (if required by your Google client)
        #[arg(long)]
        client_secret: Option<String>,
        /// Print the consent URL instead of opening a system browser
        #[arg(long)]
        no_browser: bool,
    },
    /// Show Google OAuth connection status and Google Workspace plugin modes
    Status,
    /// Revoke Google OAuth tokens and clear Google credentials from auth.json
    Revoke,
}
