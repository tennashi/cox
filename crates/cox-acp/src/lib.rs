//! Talking to an agent over the Agent Client Protocol (ACP), in Cox's terms.
//!
//! [`connect`] opens a [`Session`] with an agent, handing it the
//! [`McpServer`]s whose tools it may use, or resumes one the agent had
//! opened before, when it can. Each [`Session::send`] starts a
//! [`Turn`], which hands over what the agent sends as [`Update`]s until the
//! turn ends, and which [`Turn::cancel`] asks the agent to end early.
//! What the agent sends while no turn runs, [`Session::next_unprompted`]
//! hands over.
//! The [`Setting`]s the agent lets the human choose of the session, such
//! as its model, come with the session, and [`Session::set`] or
//! [`Turn::set`] chooses one. An agent that asks the human to log in, as
//! ACP's `auth_required` error does, offers [`LoginMethod`]s: one the
//! agent carries out itself, through `authenticate`, or one the human
//! carries out in a terminal, running the agent's own command for it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use agent_client_protocol::schema::v1::{
    AgentCapabilities, AuthCapabilities, AuthMethod, AuthenticateRequest, AvailableCommand,
    AvailableCommandInput, AvailableCommandsUpdate, CancelNotification, ClientCapabilities,
    ConfigOptionUpdate, Content, ContentBlock, ContentChunk, CreateElicitationRequest, Diff,
    ElicitationCapabilities, ElicitationFormCapabilities, EmbeddedResource,
    EmbeddedResourceResource, EnvVariable, ImageContent, InitializeRequest, LoadSessionRequest,
    McpServer as AcpMcpServer, McpServerStdio, NewSessionRequest, PermissionOptionKind,
    Plan as AcpPlan, PlanEntry as AcpPlanEntry, PlanEntryStatus, PromptRequest, PromptResponse,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse, ResourceLink,
    ResumeSessionRequest, SelectedPermissionOutcome, SessionConfigId, SessionConfigKind,
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigOptionValue,
    SessionConfigSelectOption, SessionConfigSelectOptions, SessionConfigValueId, SessionId,
    SessionInfoUpdate, SessionNotification, SessionUpdate, SetSessionConfigOptionRequest,
    StopReason as AcpStopReason, TextContent, TextResourceContents, ToolCall as AcpToolCall,
    ToolCallContent as AcpToolCallContent, ToolCallId, ToolCallLocation, ToolCallStatus,
    ToolCallUpdate, ToolKind as AcpToolKind,
};
use agent_client_protocol::schema::{MaybeUndefined, ProtocolVersion};
use agent_client_protocol::{
    AcpAgent, AcpAgentConfig, Agent, Client, ConnectTo, ConnectionTo, ErrorCode, Handled,
    LineDirection, RequestCancellationHandle, Responder, UntypedMessage,
};
use anyhow::Context;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

mod compaction;
mod question;
mod usage;

pub use compaction::{Compaction, CompactionTrigger};
pub use question::{Picked, Question, QuestionAnswer, QuestionOption, QuestionRequest};
pub use usage::{Microdollars, Tokens, Usage};

/// A way to reach an agent: a process speaking ACP on its stdio, or, in
/// tests, an in-memory channel.
pub trait Transport: ConnectTo<Client> {}

impl<T: ConnectTo<Client>> Transport for T {}

/// The target under which each line Cox and the agent send each other is
/// said, at `debug`, with `from` saying whose it is: `cox` or `agent`.
pub const WIRE: &str = "cox_acp::wire";

/// The target under which each line the agent writes to its standard error
/// is said, at `info`.
pub const STDERR: &str = "cox_acp::stderr";

/// Starts `command` (the program, then its arguments, after what it sets
/// of the environment, as `NAME=value`) as an agent process that works in
/// `cwd`, whatever folder Cox itself runs in, which may be gone. A program
/// named by a relative path is the one there from the folder Cox runs in.
/// What Cox and the agent send each other, and what the agent writes to its
/// standard error, is said a line at a time, under [`WIRE`] and
/// [`STDERR`], in the span `launch` is called in, such as its chat's. What
/// a server's environment sets is not said (see [`logged`]).
///
/// # Errors
///
/// Returns an error if `command` is empty.
pub fn launch<C: IntoIterator<Item = String>>(
    command: C,
    cwd: &Path,
) -> anyhow::Result<impl Transport + use<C>> {
    let span = tracing::Span::current();
    let asked = AcpAgent::from_args(command)?.into_config();
    Ok(
        AcpAgent::new(started_in(&asked, cwd)).with_debug(move |line, direction| {
            span.in_scope(|| match direction {
                LineDirection::Stdin => {
                    tracing::debug!(target: WIRE, from = "cox", "{}", logged(line));
                }
                LineDirection::Stdout => tracing::debug!(target: WIRE, from = "agent", "{line}"),
                LineDirection::Stderr => tracing::info!(target: STDERR, "{line}"),
            });
        }),
    )
}

/// What a shell runs to become the program of its second argument on, in
/// the folder of its first.
const IN_FOLDER: &str = r#"cd -- "$1" && shift && exec "$@""#;

/// `asked` as a shell starts it in `cwd`, since [`AcpAgent`] starts a
/// program only in the folder Cox runs in. A program named by a relative
/// path is named from the folder Cox runs in, as it was before the shell
/// changed folder.
fn started_in(asked: &AcpAgentConfig, cwd: &Path) -> AcpAgentConfig {
    let program = asked.command();
    let relative = program.is_relative() && program.components().count() > 1;
    let program = match std::path::absolute(program) {
        Ok(absolute) if relative => absolute,
        _ => program.to_owned(),
    };
    AcpAgentConfig::new("/bin/sh")
        .args(["-c", IN_FOLDER, "sh"])
        .arg(cwd.to_string_lossy())
        .arg(program.to_string_lossy())
        .args(asked.arguments())
        .envs(asked.environment())
}

/// The requests that hand the agent its MCP servers.
const HANDS_SERVERS: [&str; 3] = ["session/new", "session/load", "session/resume"];

/// What the log holds in place of the value of a variable.
const NOT_LOGGED: &str = "…";

/// `line`, a message Cox sends the agent, as the log holds it: itself,
/// but for a request that hands the agent its MCP servers, where the
/// value of each variable of a server's environment, as an API key the
/// human wrote in `mcp.json`, is left out, and the path of each address
/// among a server's arguments, as the secret the stage's tools connect
/// with. The names, and where each address leads, stay.
fn logged(line: &str) -> std::borrow::Cow<'_, str> {
    use serde_json::Value;
    let whole = std::borrow::Cow::Borrowed(line);
    if !line.contains("\"mcpServers\"") {
        return whole;
    }
    let Ok(mut message) = serde_json::from_str::<Value>(line) else {
        return whole;
    };
    let method = message.get("method").and_then(Value::as_str);
    if !method.is_some_and(|method| HANDS_SERVERS.contains(&method)) {
        return whole;
    }
    let servers = message
        .pointer_mut("/params/mcpServers")
        .and_then(Value::as_array_mut);
    for server in servers.into_iter().flatten() {
        let env = server.get_mut("env").and_then(Value::as_array_mut);
        for variable in env.into_iter().flatten() {
            if let Some(value) = variable.get_mut("value") {
                *value = Value::String(NOT_LOGGED.to_owned());
            }
        }
        let args = server.get_mut("args").and_then(Value::as_array_mut);
        for arg in args.into_iter().flatten() {
            if let Some(shown) = arg.as_str().and_then(without_path) {
                *arg = Value::String(shown);
            }
        }
    }
    message.to_string().into()
}

/// `arg` without the path and the query of the address in it, as
/// `ws://127.0.0.1:4000/…`, or `None` when it holds no address with
/// either.
fn without_path(arg: &str) -> Option<String> {
    let (scheme, rest) = arg.split_once("://")?;
    let host = rest.find(['/', '?']).map(|end| &rest[..end])?;
    (rest.len() > host.len() + 1).then(|| format!("{scheme}://{host}/{NOT_LOGGED}"))
}

/// An MCP server the agent starts for the session, to use its tools. The
/// agent runs `command` with `args`, in its own environment with `env`
/// set over it, and talks MCP over its stdio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServer {
    /// The name the agent knows the server by, and names its tools after.
    pub name: String,
    /// The program to run, as an absolute path.
    pub command: PathBuf,
    pub args: Vec<String>,
    /// The variables set for the program, each a name and its value, in
    /// the order the agent is told them.
    pub env: Vec<(String, String)>,
}

impl From<McpServer> for AcpMcpServer {
    fn from(server: McpServer) -> Self {
        let env = server
            .env
            .into_iter()
            .map(|(name, value)| EnvVariable::new(name, value))
            .collect();
        Self::Stdio(
            McpServerStdio::new(server.name, server.command)
                .args(server.args)
                .env(env),
        )
    }
}

/// How a session is asked for: working in `cwd`, an absolute path, with
/// `mcp_servers` for the agent to use, going on with the session `resume`,
/// the id of one the agent opened before, when it can, and with `meta` as
/// the request's `_meta`, what an agent reads of it as it says, and others
/// leave be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    pub cwd: PathBuf,
    pub mcp_servers: Vec<McpServer>,
    pub resume: Option<String>,
    pub meta: Option<Meta>,
}

/// What a request carries as its `_meta`, which ACP leaves to each agent
/// to read as it says.
pub type Meta = serde_json::Map<String, serde_json::Value>;

/// Connects to `agent`, opens a session as `opening` asks, and runs
/// `talk` with it. The connection closes when `talk` returns.
///
/// What the agent tells of the session as a whole, whenever it tells it,
/// between turns too, goes to `heard`: each title it gives the session, and
/// its settings each time they change.
///
/// With `resume`, the agent goes on with that session instead, when it
/// can: [`Session::resumed`] tells whether it did. What the agent tells of the session's past while
/// it resumes it is left out: the session starts from there.
///
/// When the agent asks the human to log in before it opens a session,
/// `login` is asked how, with the ways the agent offers and why the human
/// is not logged in, as far as the agent said: why the last way tried
/// failed, or else what the agent said as it refused the session. The
/// session is asked for again once the human has logged in, until `login`
/// gives up.
///
/// # Errors
///
/// Returns the error `talk` returns, or an error if the connection fails,
/// the agent refuses to open a session, or `login` gives up.
#[expect(
    clippy::too_many_lines,
    reason = "one handler for each kind of message the agent sends"
)]
pub async fn connect<T>(
    agent: impl Transport,
    opening: Opening,
    heard: impl Fn(News) + Send + Sync,
    login: impl AsyncFn(Vec<LoginMethod>, Option<String>) -> anyhow::Result<Login>,
    talk: impl AsyncFnOnce(Session) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let (updates, received) = unbounded_channel();
    let mut outcome = None;
    Client
        .builder()
        .name("cox")
        .on_receive_notification(
            async |notification: UntypedMessage, cx| {
                // ACP's schema has no async task updates, so they come
                // ahead of it, even one that tells nothing Cox shows; the
                // rest goes on to it.
                if !of_async_task(&notification) {
                    return Ok(Handled::No {
                        message: (notification, cx),
                        retry: false,
                    });
                }
                if let Some(told) = async_task(&notification) {
                    deliver(&updates, Received::Update(Update::Task(told)));
                }
                Ok(Handled::Yes)
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_notification(
            async |notification: SessionNotification, _cx| {
                // News of the session comes between turns too.
                match notification.update {
                    SessionUpdate::SessionInfoUpdate(SessionInfoUpdate {
                        title: MaybeUndefined::Value(title),
                        ..
                    }) => heard(News::Titled(title)),
                    SessionUpdate::ConfigOptionUpdate(ConfigOptionUpdate {
                        config_options,
                        ..
                    }) => heard(News::Settings(settings(config_options))),
                    SessionUpdate::AvailableCommandsUpdate(AvailableCommandsUpdate {
                        available_commands,
                        ..
                    }) => heard(News::Commands(
                        available_commands
                            .into_iter()
                            .map(SlashCommand::from)
                            .collect(),
                    )),
                    update => {
                        if let Some(update) = translate(update) {
                            deliver(&updates, update);
                        }
                    }
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async |request: RequestPermissionRequest, responder, _cx| {
                let request = PermissionRequest::new(request, responder);
                deliver(
                    &updates,
                    Received::Update(Update::PermissionRequest(request)),
                );
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async |request: CreateElicitationRequest, responder, _cx| {
                if let Some(request) = QuestionRequest::new(request, responder) {
                    deliver(&updates, Received::Update(Update::Question(request)));
                }
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(agent, async |cx: ConnectionTo<Agent>| {
            let started = match start(&cx, opening, &login).await {
                Ok(started) => started,
                Err(error) => {
                    outcome = Some(Err(error));
                    return Ok(());
                }
            };
            let Started {
                id,
                resumed,
                settings,
                login_methods,
                takes,
            } = started;
            let mut received = received;
            if resumed {
                // The agent tells what it heard of the session's past before
                // it answers, so all of it has arrived.
                while received.try_recv().is_ok() {}
            }
            let session = Session {
                cx,
                id,
                resumed,
                settings,
                login_methods,
                takes,
                updates: updates.clone(),
                received,
                turns: 0,
                tool_calls: ToolCalls::default(),
            };
            outcome = Some(talk(session).await);
            Ok(())
        })
        .await?;
    outcome.context("the connection closed before the session started")?
}

/// A session the agent opened or went on with.
struct Started {
    id: SessionId,
    /// Whether the agent went on with the session asked for.
    resumed: bool,
    /// What the agent lets the human choose of the session.
    settings: Vec<Setting>,
    /// The ways the agent offers to log in.
    login_methods: Vec<LoginMethod>,
    takes: Takes,
}

/// What the agent takes, as it said as the connection started.
#[derive(Clone, Copy, Debug)]
struct Takes {
    /// Whether it takes a file's text in the prompt, rather than a link
    /// to it (ACP's `embeddedContext`).
    files: bool,
    /// Whether it takes pictures in the prompt (ACP's `image`).
    pictures: bool,
    /// Whether it takes a line into the turn it is taking: see
    /// [`Session::steers`].
    lines: bool,
}

/// Initializes the connection, saying Cox runs the agent's command in a
/// terminal for the human to log in, and asks the human the agent's
/// questions (form elicitation, which `claude-agent-acp` needs to offer
/// Claude `AskUserQuestion` at all), and opens a session as `opening`
/// asks, or resumes the session it names when the agent can. When the
/// agent asks the human to log in first, `login` says how, and the session
/// is asked for again once they have.
async fn start(
    cx: &ConnectionTo<Agent>,
    opening: Opening,
    login: &impl AsyncFn(Vec<LoginMethod>, Option<String>) -> anyhow::Result<Login>,
) -> anyhow::Result<Started> {
    let capabilities = ClientCapabilities::new()
        .auth(AuthCapabilities::new().terminal(true))
        .elicitation(ElicitationCapabilities::new().form(ElicitationFormCapabilities::new()))
        .meta(async_tasks_capability());
    let initialized = cx
        .send_request(InitializeRequest::new(ProtocolVersion::V1).client_capabilities(capabilities))
        .block_task()
        .await?;
    let login_methods: Vec<LoginMethod> = initialized
        .auth_methods
        .iter()
        .map(LoginMethod::from)
        .collect();
    let prompts = &initialized.agent_capabilities.prompt_capabilities;
    let takes = Takes {
        files: prompts.embedded_context,
        pictures: prompts.image,
        lines: initialized
            .meta
            .as_ref()
            .and_then(|meta| meta.get("steering")?.get("supported")?.as_bool())
            .unwrap_or(false),
    };
    let Opening {
        cwd,
        mcp_servers,
        resume,
        meta,
    } = opening;
    let mcp_servers: Vec<AcpMcpServer> = mcp_servers.into_iter().map(Into::into).collect();
    if let Some(id) = resume
        && let Some(options) = resumed(
            cx,
            &initialized.agent_capabilities,
            SessionId::new(id.clone()),
            &cwd,
            &mcp_servers,
            meta.clone(),
        )
        .await
    {
        return Ok(Started {
            id: SessionId::new(id),
            resumed: true,
            settings: settings(options.unwrap_or_default()),
            login_methods,
            takes,
        });
    }
    let mut failed = None;
    let session = loop {
        let request = NewSessionRequest::new(cwd.clone())
            .mcp_servers(mcp_servers.clone())
            .meta(meta.clone());
        match cx.send_request(request).block_task().await {
            Ok(session) => break session,
            Err(error) if error.code == ErrorCode::AuthRequired => {
                let why = failed.take().or_else(|| refusal(&error));
                let how = login(login_methods.clone(), why).await?;
                failed = log_in(cx, how)
                    .await
                    .err()
                    .map(|error| format!("{error:#}"));
            }
            Err(error) => return Err(error.into()),
        }
    };
    Ok(Started {
        id: session.session_id,
        resumed: false,
        settings: settings(session.config_options.unwrap_or_default()),
        login_methods,
        takes,
    })
}

/// Logs in as `how` says: through the agent, or as the human has, in a
/// terminal, already.
async fn log_in(cx: &ConnectionTo<Agent>, how: Login) -> anyhow::Result<()> {
    if let Login::Authenticate(id) = how {
        cx.send_request(AuthenticateRequest::new(id))
            .block_task()
            .await?;
    }
    Ok(())
}

/// A way the agent offers the human to log in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginMethod {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// How to run the agent's command in a terminal for the human to log
    /// in, for a way the human carries out there; `None` for one the agent
    /// carries out itself, through `authenticate`.
    pub terminal: Option<TerminalLogin>,
}

/// What to add to the agent's command, run in a terminal, for the human to
/// log in there: it has logged in once the command exits with 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalLogin {
    pub args: Vec<String>,
    /// Over what the command sets of its environment.
    pub env: BTreeMap<String, String>,
}

impl From<&AuthMethod> for LoginMethod {
    fn from(method: &AuthMethod) -> Self {
        let terminal = match method {
            AuthMethod::Terminal(terminal) => Some(TerminalLogin {
                args: terminal.args.clone(),
                env: terminal.env.clone().into_iter().collect(),
            }),
            _ => None,
        };
        Self {
            id: method.id().to_string(),
            name: method.name().to_owned(),
            description: method.description().map(str::to_owned),
            terminal,
        }
    }
}

/// How the human logged in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    /// Through the agent, the way of this id, which the agent carries out
    /// when asked to.
    Authenticate(String),
    /// In a terminal, which the human has done.
    Done,
}

/// Whether `error` is the agent's asking the human to log in, as when it
/// refuses a prompt so.
#[must_use]
pub fn needs_login(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<agent_client_protocol::Error>()
            .is_some_and(|error| error.code == ErrorCode::AuthRequired)
    })
}

/// Why the agent asks the human to log in, when `error`, its asking, says
/// more than that they have to: see [`refusal`].
#[must_use]
pub fn login_refusal(error: &anyhow::Error) -> Option<String> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<agent_client_protocol::Error>())
        .and_then(refusal)
}

/// What `error` says beyond its code's own words, as "Authentication
/// required": its message, when it is another, and its data. An agent
/// that lets the human log in and still refuses them says why so, as
/// Gemini CLI does of an account that needs `GOOGLE_CLOUD_PROJECT`.
fn refusal(error: &agent_client_protocol::Error) -> Option<String> {
    let message = error.message.trim();
    let message = (!message.is_empty() && message != error.code.to_string()).then_some(message);
    let data = error.data.as_ref().and_then(|data| match data {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.trim().to_owned()),
        data => Some(data.to_string()),
    });
    let said: Vec<&str> = message
        .into_iter()
        .chain(data.as_deref())
        .filter(|part| !part.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join(": "))
}

/// Whether `error`, which ended a turn, is the agent's saying the account
/// reached a usage or rate limit: an error whose `data` has `errorKind`
/// `rate_limit`, as `claude-agent-acp` fails such a turn.
#[must_use]
pub fn limited(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<agent_client_protocol::Error>()
            .and_then(|error| error.data.as_ref())
            .and_then(|data| data.get("errorKind"))
            .is_some_and(|kind| kind == "rate_limit")
    })
}

/// What `error`, which ended a turn, says, in a line: its message, as the
/// agent wrote it, without the data that came with it, nor the words
/// "Internal error" `claude-agent-acp` puts first; or else all of it.
#[must_use]
pub fn said(error: &anyhow::Error) -> String {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<agent_client_protocol::Error>())
        .filter(|error| !error.message.is_empty())
        .map_or_else(
            || format!("{error:#}"),
            |error| {
                let message = error.message.as_str();
                message
                    .strip_prefix("Internal error: ")
                    .unwrap_or(message)
                    .to_owned()
            },
        )
}

/// Asks the agent to go on with session `id`, working in `cwd`, with
/// `mcp_servers` and `meta`, and returns, when it does, the settings it says the
/// session has, if it says. An agent that can resume a session without
/// telling its past is asked to, since the past is not shown again; one
/// that can only load it, telling its past, is asked to load it. An agent
/// that can do neither, or refuses, does not go on with it.
async fn resumed(
    cx: &ConnectionTo<Agent>,
    capabilities: &AgentCapabilities,
    id: SessionId,
    cwd: &std::path::Path,
    mcp_servers: &[AcpMcpServer],
    meta: Option<Meta>,
) -> Option<Option<Vec<SessionConfigOption>>> {
    if capabilities.session_capabilities.resume.is_some() {
        let request = ResumeSessionRequest::new(id, cwd)
            .mcp_servers(mcp_servers.to_vec())
            .meta(meta);
        let response = cx.send_request(request).block_task().await.ok()?;
        Some(response.config_options)
    } else if capabilities.load_session {
        let request = LoadSessionRequest::new(id, cwd)
            .mcp_servers(mcp_servers.to_vec())
            .meta(meta);
        let response = cx.send_request(request).block_task().await.ok()?;
        Some(response.config_options)
    } else {
        None
    }
}

/// Asks the agent to set the setting `id` of `session` to `value`, and
/// returns all the settings, as they are then.
async fn set(
    cx: &ConnectionTo<Agent>,
    session: &SessionId,
    id: &str,
    value: &str,
) -> anyhow::Result<Vec<Setting>> {
    let request = SetSessionConfigOptionRequest::new(
        session.clone(),
        SessionConfigId::new(id),
        SessionConfigOptionValue::value_id(SessionConfigValueId::new(value)),
    );
    let response = cx.send_request(request).block_task().await?;
    Ok(settings(response.config_options))
}

/// The name of `category`, as ACP writes it.
fn category(category: SessionConfigOptionCategory) -> String {
    match category {
        SessionConfigOptionCategory::Mode => "mode".to_owned(),
        SessionConfigOptionCategory::Model => "model".to_owned(),
        SessionConfigOptionCategory::ModelConfig => "model_config".to_owned(),
        SessionConfigOptionCategory::ThoughtLevel => "thought_level".to_owned(),
        SessionConfigOptionCategory::Other(name) => name,
        // A category newer than this version of Cox knows.
        _ => String::new(),
    }
}

/// The settings of `options` that Cox shows: those that choose one of a
/// list. A toggle, which an agent offers only to a client that says it
/// shows one, or a kind newer than this version of Cox knows, is left out.
fn settings(options: Vec<SessionConfigOption>) -> Vec<Setting> {
    options
        .into_iter()
        .filter_map(|option| {
            let SessionConfigKind::Select(select) = option.kind else {
                return None;
            };
            let choice = |group: Option<&str>| {
                let group = group.map(str::to_owned);
                move |value: SessionConfigSelectOption| Choice {
                    id: value.value.0.to_string(),
                    name: value.name,
                    description: value.description,
                    group: group.clone(),
                }
            };
            let choices = match select.options {
                SessionConfigSelectOptions::Ungrouped(values) => {
                    values.into_iter().map(choice(None)).collect()
                }
                SessionConfigSelectOptions::Grouped(groups) => groups
                    .into_iter()
                    .flat_map(|group| {
                        let choice = choice(Some(&group.name));
                        group.options.into_iter().map(choice)
                    })
                    .collect(),
                _ => Vec::new(),
            };
            Some(Setting {
                id: option.id.0.to_string(),
                name: option.name,
                description: option.description,
                category: option.category.map(category),
                value: select.current_value.0.to_string(),
                choices,
            })
        })
        .collect()
}

/// What the connection hands to the session, in the order the agent sent
/// it: an update ready to show, news of a tool call, which the session
/// gathers until the call ends, or the answer to a turn's prompt.
enum Received {
    Update(Update),
    ToolCall {
        id: ToolCallId,
        title: Option<String>,
        kind: Option<ToolKind>,
        locations: Option<Vec<PathBuf>>,
        content: Option<Vec<ToolCallContent>>,
        status: Option<ToolCallStatus>,
        /// What its `_meta` tells of the compaction it is, when it is one.
        compaction: Option<compaction::Told>,
    },
    /// The agent answered the prompt of the session's turn `turn`, its
    /// turns counted from 1.
    Answered {
        turn: u64,
        answer: agent_client_protocol::Result<PromptResponse>,
    },
}

/// What the agent has told of a tool call that has not ended, for its
/// permission request, which may leave it out.
#[derive(Clone, Debug, Default)]
struct Known {
    title: Option<String>,
    kind: Option<ToolKind>,
    locations: Vec<PathBuf>,
}

/// What is known of a session's tool calls: of each that has not ended,
/// and of each that has, how it ended.
#[derive(Debug, Default)]
struct ToolCalls {
    open: HashMap<ToolCallId, Known>,
    /// The calls that ended, kept for the session: the agent may tell of
    /// one after its end, as `claude-agent-acp` tells how much a
    /// compaction saved in `_meta` once it completed, which is no new
    /// call starting.
    ended: HashMap<ToolCallId, Ended>,
    /// The calls that are compactions of the context, kept for the
    /// session, as the agent tells of one after its end.
    compactions: HashMap<ToolCallId, compaction::Compacting>,
}

/// What is known of a tool call that ended.
#[derive(Clone, Debug)]
struct Ended {
    title: Option<String>,
    kind: Option<ToolKind>,
    result: ToolCallResult,
}

/// Hands `received` to the session: to the turn that is running, or to
/// [`Session::next_unprompted`] while none runs. The receiver lives as long
/// as the session, so sending only fails after `talk` has returned, when
/// there is no one left to show it to.
fn deliver(updates: &UnboundedSender<Received>, received: Received) {
    let _ = updates.send(received);
}

/// The parts of a session update Cox uses, or `None` for the rest.
fn translate(update: SessionUpdate) -> Option<Received> {
    match update {
        SessionUpdate::AgentMessageChunk(ContentChunk {
            content: ContentBlock::Text(text),
            ..
        }) => Some(Received::Update(Update::ReplyText(text.text))),
        SessionUpdate::AgentThoughtChunk(ContentChunk {
            content: ContentBlock::Text(text),
            ..
        }) => Some(Received::Update(Update::ThoughtText(text.text))),
        SessionUpdate::Plan(AcpPlan { entries, .. }) => Some(Received::Update(Update::Plan(
            entries.into_iter().map(PlanEntry::from).collect(),
        ))),
        SessionUpdate::ToolCall(AcpToolCall {
            tool_call_id,
            title,
            kind,
            content,
            locations,
            status,
            meta,
            ..
        }) => Some(Received::ToolCall {
            id: tool_call_id,
            title: Some(title),
            kind: Some(kind.into()),
            locations: Some(paths(locations)),
            content: Some(translate_content(content)),
            status: Some(status),
            compaction: compaction::Told::of(meta.as_ref()),
        }),
        SessionUpdate::ToolCallUpdate(ToolCallUpdate {
            tool_call_id,
            fields,
            meta,
            ..
        }) => Some(Received::ToolCall {
            id: tool_call_id,
            title: fields.title,
            kind: fields.kind.map(ToolKind::from),
            locations: fields.locations.map(paths),
            content: fields.content.map(translate_content),
            status: fields.status,
            compaction: compaction::Told::of(meta.as_ref()),
        }),
        SessionUpdate::UsageUpdate(update) => Some(Received::Update(Update::Usage(update.into()))),
        _ => None,
    }
}

/// The `_meta` of the capabilities Cox declares as the connection
/// starts, asking for async task updates: `claude-agent-acp` sends them
/// to a client that declares `asyncTasks` in the `JetBrains` AIR extension
/// of version 1 (`clientSupportsAirCapability`), and other agents leave
/// it be.
fn async_tasks_capability() -> Meta {
    let meta = serde_json::json!({
        "jetbrains": { "air": { "version": 1, "capabilities": ["asyncTasks"] } }
    });
    let serde_json::Value::Object(meta) = meta else {
        unreachable!("the capability is an object");
    };
    meta
}

/// Whether `notification` is a `session/update` of `claude-agent-acp`'s
/// async tasks, of whatever kind.
fn of_async_task(notification: &UntypedMessage) -> bool {
    notification.method == "session/update"
        && notification
            .params
            .get("update")
            .and_then(|update| update.get("sessionUpdate"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|kind| kind.starts_with("async_task_"))
}

/// The async task `notification` tells of, when it is a `session/update`
/// of `claude-agent-acp`'s async tasks: `async_task_spawned` starts a
/// task, with its name, description and kind, `async_task_state_update`
/// tells its state, of which `completed`, `failed` and `stopped` end it,
/// and `async_task_progress` may tell what it does anew. Progress that
/// tells nothing of what it does is left out, as is anything malformed.
fn async_task(notification: &UntypedMessage) -> Option<Task> {
    if notification.method != "session/update" {
        return None;
    }
    let update = notification.params.get("update")?;
    let id = update.get("asyncTaskId")?.as_str()?.to_owned();
    let told = |field: &str| {
        update
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|told| !told.is_empty())
            .map(str::to_owned)
    };
    let task = match update.get("sessionUpdate")?.as_str()? {
        "async_task_spawned" => Task {
            id,
            running: true,
            started: true,
            name: told("name"),
            description: told("description"),
            kind: told("taskType"),
        },
        "async_task_state_update" => Task {
            id,
            running: !matches!(
                update.get("state")?.as_str()?,
                "completed" | "failed" | "stopped"
            ),
            ..Task::default()
        },
        "async_task_progress" => Task {
            id,
            running: true,
            description: Some(told("description")?),
            ..Task::default()
        },
        _ => return None,
    };
    Some(task)
}

/// The paths of the files a tool call works on.
fn paths(locations: Vec<ToolCallLocation>) -> Vec<PathBuf> {
    locations
        .into_iter()
        .map(|location| location.path)
        .collect()
}

/// The parts of a tool call's content Cox shows: text and changes to files.
/// Images, resources and terminals are left out.
fn translate_content(content: Vec<AcpToolCallContent>) -> Vec<ToolCallContent> {
    content
        .into_iter()
        .filter_map(|content| match content {
            AcpToolCallContent::Content(Content {
                content: ContentBlock::Text(text),
                ..
            }) => Some(ToolCallContent::Text(text.text)),
            AcpToolCallContent::Diff(Diff {
                path,
                old_text,
                new_text,
                ..
            }) => Some(ToolCallContent::Diff {
                path,
                old_text,
                new_text,
            }),
            _ => None,
        })
        .collect()
}

/// What the agent tells of a session as a whole, between turns too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The agent gave the session a title, in place of any it gave before.
    Titled(String),
    /// The session's settings changed, as the agent changes them on its
    /// own: all of them, as they are now.
    Settings(Vec<Setting>),
    /// The commands the agent runs when a prompt starts with `/` and one
    /// of their names, all of them, in place of those it told before.
    Commands(Vec<SlashCommand>),
}

/// A command the agent runs when the human's line starts with `/` and its
/// name, as `/compact`, with what follows the name as its input: ACP's
/// available command.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SlashCommand {
    /// Its name, without the `/`.
    pub name: String,
    /// What it does, for the human.
    pub description: String,
    /// What to write after the name, for a command that takes input, as
    /// the agent hints it.
    pub hint: Option<String>,
}

impl From<AvailableCommand> for SlashCommand {
    fn from(command: AvailableCommand) -> Self {
        let hint = command.input.and_then(|input| match input {
            AvailableCommandInput::Unstructured(input) => Some(input.hint),
            // A kind of input Cox does not know yet hints nothing.
            _ => None,
        });
        Self {
            // Some agents name their commands with the `/`.
            name: command
                .name
                .strip_prefix('/')
                .unwrap_or(&command.name)
                .to_owned(),
            description: command.description,
            hint,
        }
    }
}

/// Something of a session that the agent lets the human choose, such as
/// the model it uses: ACP's session config option, of the kind that
/// chooses one of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// The id the agent knows it by, to set it.
    pub id: String,
    /// What the human knows it by, as `Model`.
    pub name: String,
    pub description: Option<String>,
    /// What it is, as ACP names it, for a client that treats some apart,
    /// such as `model`, `mode` or `thought_level`, if the agent says.
    pub category: Option<String>,
    /// The id of the choice it is set to.
    pub value: String,
    /// What it can be set to.
    pub choices: Vec<Choice>,
}

/// One of the values a [`Setting`] can be set to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The id the agent knows it by.
    pub id: String,
    /// What the human knows it by.
    pub name: String,
    pub description: Option<String>,
    /// The name of the group of choices it is listed under, if the agent
    /// groups them.
    pub group: Option<String>,
}

/// A conversation with an agent.
pub struct Session {
    cx: ConnectionTo<Agent>,
    id: SessionId,
    resumed: bool,
    settings: Vec<Setting>,
    login_methods: Vec<LoginMethod>,
    takes: Takes,
    /// Where the answer to each prompt goes, after what the agent sent
    /// before it.
    updates: UnboundedSender<Received>,
    received: UnboundedReceiver<Received>,
    /// How many turns the session has started.
    turns: u64,
    /// What is known of each tool call.
    tool_calls: ToolCalls,
}

impl Session {
    /// The id the agent gave the session, to resume it with later.
    #[must_use]
    pub fn id(&self) -> String {
        self.id.to_string()
    }

    /// Whether the agent went on with a session it had opened before,
    /// rather than opening a new one.
    #[must_use]
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// What the agent lets the human choose of the session, as it was when
    /// the session opened.
    #[must_use]
    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    /// Whether the agent takes a line the human sends while it takes a
    /// turn into that turn, as it goes ([`Turn::steer`]), rather than
    /// only as a turn of its own once the turn ends: an agent that does
    /// says so as the connection starts (`_meta.steering.supported`, as
    /// `claude-agent-acp` says it).
    #[must_use]
    pub fn steers(&self) -> bool {
        self.takes.lines
    }

    /// The ways the agent offers the human to log in.
    #[must_use]
    pub fn login_methods(&self) -> &[LoginMethod] {
        &self.login_methods
    }

    /// Logs in as `how` says, as when the agent refused a prompt until the
    /// human does.
    ///
    /// # Errors
    ///
    /// Returns an error if the agent fails to log in, or the connection
    /// fails.
    pub async fn log_in(&self, how: Login) -> anyhow::Result<()> {
        log_in(&self.cx, how).await
    }

    /// Asks the agent to set the setting `id` to `value`, and returns all
    /// the settings, as they are then: setting one, such as the model, can
    /// change what others can be.
    ///
    /// # Errors
    ///
    /// Returns an error if the agent refuses, or the connection fails.
    pub async fn set(&mut self, id: &str, value: &str) -> anyhow::Result<Vec<Setting>> {
        let settings = set(&self.cx, &self.id, id, value).await?;
        self.settings.clone_from(&settings);
        Ok(settings)
    }

    /// The next thing the agent sends while no turn runs, as when it goes
    /// on on its own once work it left running ends: `claude-agent-acp`
    /// does, when a task Claude Code ran in the background ends after the
    /// turn that started it. Waits until the agent sends something, and
    /// answers `None` once the connection has closed. Cancelled, it loses
    /// nothing.
    pub async fn next_unprompted(&mut self) -> Option<Update> {
        loop {
            let received = self.received.recv().await?;
            if let Some(update) = follow(&mut self.tool_calls, received) {
                return Some(update);
            }
        }
    }

    /// Asks the agent to stop what it does on its own while no turn runs
    /// (see [`Session::next_unprompted`]), as [`Turn::cancel`] does a turn.
    ///
    /// # Errors
    ///
    /// Returns an error if the connection fails.
    pub fn cancel(&self) -> anyhow::Result<()> {
        self.cx
            .send_notification(CancelNotification::new(self.id.clone()))?;
        Ok(())
    }

    /// Sends `blocks` to the agent as a prompt, starting a turn. What the
    /// agent sent before, and was not taken with
    /// [`Session::next_unprompted`], comes first in the turn.
    pub fn send(&mut self, blocks: impl IntoIterator<Item = Block>) -> Turn<'_> {
        let prompt = PromptRequest::new(self.id.clone(), content(blocks, self.takes));
        self.tool_calls.open.clear();
        self.turns += 1;
        let turn = self.turns;
        let sent = self.cx.send_request(prompt);
        let cancellation = sent.cancellation_handle();
        let updates = self.updates.clone();
        // Taken in order, the answer comes after the updates the agent sent
        // before it, and before those it sends after, of no turn.
        let unsent = sent.on_receiving_result(move |answer| {
            deliver(&updates, Received::Answered { turn, answer });
            std::future::ready(Ok(()))
        });
        Turn {
            cx: &self.cx,
            session: &self.id,
            takes: self.takes,
            received: &mut self.received,
            tool_calls: &mut self.tool_calls,
            number: turn,
            cancellation,
            answer: unsent.err().map(Err),
        }
    }
}

/// `blocks` as the agent `takes` them.
fn content(blocks: impl IntoIterator<Item = Block>, takes: Takes) -> Vec<ContentBlock> {
    blocks
        .into_iter()
        .map(|block| match block {
            Block::Text(text) => ContentBlock::Text(TextContent::new(text)),
            Block::File(path) => file_block(&path, takes.files),
            Block::Quote { uri, text } => quote_block(uri, text, takes.files),
            Block::Picture { path, mime } => picture_block(&path, mime, takes.pictures),
        })
        .collect()
}

/// The method of the request that steers a turn, as `claude-agent-acp`
/// names it.
const STEER: &str = "_session/steering";

/// How a line steered into a turn went (see [`Turn::steer`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steered {
    /// The agent took it into the turn, which goes on with it.
    Taken,
    /// The turn was ending, so the agent did not take it: it goes as a
    /// prompt of its own once the turn has ended.
    TooLate,
}

/// A block of a prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Text(String),
    /// A file the human points the agent to, by its absolute path.
    File(PathBuf),
    /// Text the human hands the agent from elsewhere, with where it is
    /// from, as a URI: the lines of a file, as `file:///src/main.rs#L3-5`,
    /// a page's address, or what in Cox shows it.
    Quote {
        uri: String,
        text: String,
    },
    /// A picture the human hands the agent: a file, by its absolute path,
    /// and its media type. It goes as it is: whoever makes the block has
    /// made it one the agent takes.
    Picture {
        path: PathBuf,
        mime: &'static str,
    },
}

impl From<String> for Block {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// The largest file whose text goes in the prompt: a larger one goes as
/// a link, for the agent to read as much of it as it wants.
const LARGEST_EMBEDDED: u64 = 256 * 1024;

/// The file at `path` as a block of a prompt: its text, when the agent
/// `embeds` files and it is text, and not too large, or else a link to
/// it.
fn file_block(path: &Path, embeds: bool) -> ContentBlock {
    let uri = file_uri(path);
    let text = embeds
        .then(|| std::fs::metadata(path).ok())
        .flatten()
        .filter(|metadata| metadata.len() <= LARGEST_EMBEDDED)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok());
    if let Some(text) = text {
        return ContentBlock::Resource(EmbeddedResource::new(
            EmbeddedResourceResource::TextResourceContents(TextResourceContents::new(text, uri)),
        ));
    }
    let name = path
        .file_name()
        .map_or_else(|| uri.clone(), |name| name.to_string_lossy().into_owned());
    ContentBlock::ResourceLink(ResourceLink::new(name, uri))
}

/// `text`, from `uri`, as a block of a prompt: a resource of that URI with
/// that text, when the agent `embeds` resources, or else the text after a
/// line that says where it is from, fenced so that what it says stays
/// apart from the line.
fn quote_block(uri: String, text: String, embeds: bool) -> ContentBlock {
    if embeds {
        return ContentBlock::Resource(EmbeddedResource::new(
            EmbeddedResourceResource::TextResourceContents(TextResourceContents::new(text, uri)),
        ));
    }
    let fence = "`".repeat(longest_run(&text, '`').max(2) + 1);
    ContentBlock::Text(TextContent::new(format!(
        "From {uri}:\n\n{fence}\n{text}\n{fence}"
    )))
}

/// The picture at `path`, of the media type `mime`, as a block of a
/// prompt: the picture, when the agent takes `images`, or else a link to
/// the file, for the agent to read.
fn picture_block(path: &Path, mime: &str, images: bool) -> ContentBlock {
    let uri = file_uri(path);
    if images && let Ok(picture) = std::fs::read(path) {
        return ContentBlock::Image(ImageContent::new(STANDARD.encode(picture), mime).uri(uri));
    }
    let name = path
        .file_name()
        .map_or_else(|| uri.clone(), |name| name.to_string_lossy().into_owned());
    ContentBlock::ResourceLink(ResourceLink::new(name, uri).mime_type(mime))
}

/// How many of `letter` the longest run of it in `text` has.
fn longest_run(text: &str, letter: char) -> usize {
    text.split(|other| other != letter)
        .map(str::len)
        .max()
        .unwrap_or(0)
}

/// The `file:` URI of the absolute path `path`.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    url::Url::from_file_path(path)
        .map_or_else(|()| format!("file://{}", path.display()), String::from)
}

/// One prompt and everything the agent does in answer to it.
pub struct Turn<'s> {
    cx: &'s ConnectionTo<Agent>,
    session: &'s SessionId,
    takes: Takes,
    received: &'s mut UnboundedReceiver<Received>,
    tool_calls: &'s mut ToolCalls,
    /// Which of the session's turns it is.
    number: u64,
    /// Asks the agent to drop the prompt, when the turn is dropped before
    /// it ends.
    cancellation: RequestCancellationHandle,
    /// The agent's answer to the prompt, once it has arrived.
    answer: Option<agent_client_protocol::Result<PromptResponse>>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if self.answer.is_none() {
            // Once the agent has answered, this asks nothing.
            let _ = self.cancellation.cancel();
        }
    }
}

impl Turn<'_> {
    /// The next thing the agent sends in this turn, or `None` once the turn
    /// has ended. When the turn ends cancelled, each tool call it left
    /// running ends then, as [`ToolCallResult::Cancelled`].
    pub async fn next(&mut self) -> Option<Update> {
        loop {
            if let Some(answer) = &self.answer {
                let cancelled = matches!(
                    answer,
                    Ok(PromptResponse {
                        stop_reason: AcpStopReason::Cancelled,
                        ..
                    })
                );
                return cancelled
                    .then(|| self.drop_tool_call())
                    .flatten()
                    .map(Update::ToolCall);
            }
            let Some(received) = self.received.recv().await else {
                // The session holds a sender, so the channel stays open.
                unreachable!("the session's updates are open while it is");
            };
            match received {
                Received::Answered { turn, answer } if turn == self.number => {
                    let tokens = answer
                        .as_ref()
                        .ok()
                        .and_then(|answer| answer.usage.clone())
                        .map(Tokens::from);
                    self.answer = Some(answer);
                    if let Some(tokens) = tokens {
                        return Some(Update::TurnTokens(tokens));
                    }
                }
                received => {
                    if let Some(update) = follow(self.tool_calls, received) {
                        return Some(update);
                    }
                }
            }
        }
    }

    /// Forgets one of the tool calls that have not ended, if any is left,
    /// and returns it as cancelled.
    fn drop_tool_call(&mut self) -> Option<ToolCall> {
        let id = self.tool_calls.open.keys().next()?.clone();
        let known = self.tool_calls.open.remove(&id).unwrap_or_default();
        self.tool_calls.ended.insert(
            id.clone(),
            Ended {
                title: known.title.clone(),
                kind: known.kind,
                result: ToolCallResult::Cancelled,
            },
        );
        Some(ToolCall {
            id: id.to_string(),
            title: known.title,
            kind: known.kind,
            content: None,
            result: Some(ToolCallResult::Cancelled),
        })
    }

    /// Asks the agent to end the turn early. The turn goes on until the
    /// agent has stopped, which it tells with [`StopReason::Cancelled`];
    /// until then, updates still arrive, and a permission request waiting
    /// for an answer, or one that arrives after this, is to be answered
    /// with [`PermissionAnswer::Cancel`].
    ///
    /// # Errors
    ///
    /// Returns an error if the connection fails.
    pub fn cancel(&self) -> anyhow::Result<()> {
        self.cx
            .send_notification(CancelNotification::new(self.session.clone()))?;
        Ok(())
    }

    /// Hands the agent `blocks`, a line the human sent while the turn
    /// runs, to take into it, for an agent that [`Session::steers`]: the
    /// agent goes on with the line in the turn, which ends once it has
    /// answered it too. It does not start a turn of its own when the turn
    /// is ending: the answer says so, for the line to go as a prompt.
    ///
    /// # Errors
    ///
    /// Returns an error if the agent refuses, or the connection fails.
    pub async fn steer(&self, blocks: impl IntoIterator<Item = Block>) -> anyhow::Result<Steered> {
        let params = serde_json::json!({
            "sessionId": self.session,
            "prompt": content(blocks, self.takes),
            "_meta": { "steering": { "idleBehavior": "promptRequired" } },
        });
        let answer = self
            .cx
            .send_request(UntypedMessage::new(STEER, params)?)
            .block_task()
            .await?;
        steered(&answer)
    }

    /// Asks the agent to set the setting `id` to `value` while the turn
    /// runs, as [`Session::set`] does.
    ///
    /// # Errors
    ///
    /// Returns an error if the agent refuses, or the connection fails.
    pub async fn set(&self, id: &str, value: &str) -> anyhow::Result<Vec<Setting>> {
        set(self.cx, self.session, id, value).await
    }

    /// Waits for the turn to end, and returns why it ended. Updates not taken
    /// with [`Turn::next`] are dropped.
    ///
    /// # Errors
    ///
    /// Returns the error the agent answered the prompt with, or an error if
    /// the connection fails.
    pub async fn end(mut self) -> anyhow::Result<StopReason> {
        loop {
            if let Some(answer) = self.answer.take() {
                return Ok(StopReason::from(answer?.stop_reason));
            }
            self.next().await;
        }
    }
}

/// Takes `received`, what the agent sent, given what is known of the
/// tool calls that have not ended, and returns what there is to show of
/// it, if anything.
fn follow(tool_calls: &mut ToolCalls, received: Received) -> Option<Update> {
    match received {
        Received::Update(Update::PermissionRequest(mut request)) => {
            if let Some(known) = tool_calls.open.get(&request.request.tool_call.tool_call_id) {
                request.fill(known);
            }
            Some(Update::PermissionRequest(request))
        }
        Received::Update(update) => Some(update),
        // A turn dropped before it ended gets its answer no more.
        Received::Answered { .. } => None,
        Received::ToolCall {
            id,
            title,
            kind,
            locations,
            content,
            status,
            compaction,
        } => {
            if compaction.is_some() || tool_calls.compactions.contains_key(&id) {
                let failed = status == Some(ToolCallStatus::Failed);
                let error = content.and_then(|content| {
                    content.into_iter().find_map(|content| match content {
                        ToolCallContent::Text(text) => Some(text),
                        ToolCallContent::Diff { .. } => None,
                    })
                });
                return tool_calls
                    .compactions
                    .entry(id)
                    .or_default()
                    .follow(compaction, failed, error)
                    .map(Update::Compaction);
            }
            let told = Known {
                title,
                kind,
                locations: locations.unwrap_or_default(),
            };
            follow_tool_call(tool_calls, id, told, content, status).map(Update::ToolCall)
        }
    }
}

/// Records news of a tool call, what it is `told` to be, and returns the
/// call when there is something new to show: it started, its title or
/// content changed, or it ended. A kind or locations not told stay as
/// they were. News of a call that ended starts no call again: it shows
/// only when it tells a new title or content, with how the call ended.
fn follow_tool_call(
    tool_calls: &mut ToolCalls,
    id: ToolCallId,
    told: Known,
    content: Option<Vec<ToolCallContent>>,
    status: Option<ToolCallStatus>,
) -> Option<ToolCall> {
    let title = told.title;
    let kind = told.kind;
    let result = match status {
        Some(ToolCallStatus::Completed) => Some(ToolCallResult::Completed),
        Some(ToolCallStatus::Failed) => Some(ToolCallResult::Failed),
        _ => None,
    };
    let shown_id = id.to_string();
    if let Some(ended) = tool_calls.ended.get_mut(&id) {
        let retitled = title.is_some() && title != ended.title;
        if retitled {
            ended.title = title;
        }
        if kind.is_some() {
            ended.kind = kind;
        }
        if let Some(result) = result {
            ended.result = result;
        }
        return (retitled || content.is_some()).then(|| ToolCall {
            id: shown_id,
            title: ended.title.clone(),
            kind: ended.kind,
            content,
            result: Some(ended.result),
        });
    }
    if let Some(result) = result {
        let known = tool_calls.open.remove(&id).unwrap_or_default();
        let title = title.or(known.title);
        let kind = kind.or(known.kind);
        tool_calls.ended.insert(
            id,
            Ended {
                title: title.clone(),
                kind,
                result,
            },
        );
        return Some(ToolCall {
            id: shown_id,
            title,
            kind,
            content,
            result: Some(result),
        });
    }
    let started = !tool_calls.open.contains_key(&id);
    let known = tool_calls.open.entry(id).or_default();
    if kind.is_some() {
        known.kind = kind;
    }
    if !told.locations.is_empty() {
        known.locations = told.locations;
    }
    let retitled = title.is_some() && title != known.title;
    if retitled {
        known.title = title;
    }
    (started || retitled || content.is_some()).then(|| ToolCall {
        id: shown_id,
        title: known.title.clone(),
        kind: known.kind,
        content,
        result: None,
    })
}

/// How the agent `answer`ed a line steered into a turn.
fn steered(answer: &serde_json::Value) -> anyhow::Result<Steered> {
    match answer["outcome"].as_str() {
        Some("injected") => Ok(Steered::Taken),
        Some("promptRequired") => Ok(Steered::TooLate),
        _ => anyhow::bail!("the agent answered the steered line with {answer}"),
    }
}

/// Something the agent sends during a turn.
pub enum Update {
    /// A piece of the agent's reply.
    ReplyText(String),
    /// A piece of what the agent thinks on its way to the reply.
    ThoughtText(String),
    /// The plan the agent works to, all of it, in place of the plan it
    /// sent before.
    Plan(Vec<PlanEntry>),
    /// The agent asks to be allowed to run a tool call.
    PermissionRequest(PermissionRequest),
    /// The agent asks the human questions, for them to answer by choosing
    /// among options, or in their own words.
    Question(QuestionRequest),
    /// A tool call the agent made started, was retitled, changed what it
    /// shows, or ended.
    ToolCall(ToolCall),
    /// Work the agent runs apart from its turns, such as a command it
    /// left running in the background, or a turn it took by itself,
    /// started or ended.
    Task(Task),
    /// How full the session's context is, and what the session cost so
    /// far, when the agent tells it: in a turn, or as it goes on by
    /// itself.
    Usage(Usage),
    /// The tokens the turn spent, as the agent told them as it answered
    /// the prompt: the last update of the turn.
    TurnTokens(Tokens),
    /// The agent compacted the session's context, by itself while no
    /// turn ran, or in a turn, as the context filled up or the human
    /// asked: once it ended. Its tool call shows as nothing else.
    Compaction(Compaction),
}

/// Work the agent runs apart from its turns, as `claude-agent-acp` tells
/// of it to a client that asks for its async tasks: a command or a
/// subagent left running in the background, or a turn Claude Code took
/// by itself while no prompt ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    /// The same for every update of one task.
    pub id: String,
    /// Whether the task runs still: it ends once completed, failed or
    /// stopped.
    pub running: bool,
    /// Whether this tells the task starts, as the agent tells first, with
    /// what it is: an update of one that goes on, or ends, does not.
    pub started: bool,
    /// What it goes by, as the agent tells it starts: the command, for
    /// one left running, or "Claude is working", for a turn it took by
    /// itself.
    pub name: Option<String>,
    /// What it does, as the agent tells it starts, or anew as it goes on:
    /// for a turn the agent took by itself, what started it.
    pub description: Option<String>,
    /// What kind of task it is, as the agent tells it starts: "shell" for
    /// a command, "turn" for a turn the agent took by itself, or another,
    /// as "monitor".
    pub kind: Option<String>,
}

/// A tool call the agent made, as it stands.
pub struct ToolCall {
    /// Tells the calls of a session apart: the news of one call carries the
    /// same id from start to end.
    pub id: String,
    /// The title the agent gave the call, if any.
    pub title: Option<String>,
    /// What kind of call it is, as running a command, if the agent said.
    pub kind: Option<ToolKind>,
    /// What the call shows from now on, in place of what it showed before,
    /// or `None` when that stays as it was.
    pub content: Option<Vec<ToolCallContent>>,
    /// How the call ended, or `None` while it runs.
    pub result: Option<ToolCallResult>,
}

/// A step of the plan the agent works to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEntry {
    /// What the step is to do.
    pub text: String,
    pub state: PlanState,
}

/// How far a step of the plan has gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanState {
    Pending,
    InProgress,
    Completed,
}

impl From<AcpPlanEntry> for PlanEntry {
    fn from(entry: AcpPlanEntry) -> Self {
        let state = match entry.status {
            PlanEntryStatus::InProgress => PlanState::InProgress,
            PlanEntryStatus::Completed => PlanState::Completed,
            // A state newer than this version of Cox knows is taken as
            // not started.
            _ => PlanState::Pending,
        };
        Self {
            text: entry.content,
            state,
        }
    }
}

/// Something a tool call shows: what it is about to do, such as a change to
/// a file, or what it did, such as a command's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolCallContent {
    Text(String),
    /// A change to the file at `path`, from `old_text` to `new_text`.
    /// Without `old_text`, the file is new.
    Diff {
        path: PathBuf,
        old_text: Option<String>,
        new_text: String,
    },
}

/// What kind of tool a call is, as ACP sorts them: what it does, whatever
/// the agent names its tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Execute,
    Think,
    Fetch,
    SwitchMode,
    /// Another kind, or a kind newer than this version of Cox knows.
    Other,
}

impl ToolKind {
    /// Every kind, in the order ACP lists them.
    pub const ALL: [Self; 10] = [
        Self::Read,
        Self::Edit,
        Self::Delete,
        Self::Move,
        Self::Search,
        Self::Execute,
        Self::Think,
        Self::Fetch,
        Self::SwitchMode,
        Self::Other,
    ];

    /// The kind's name, as ACP writes it, as `edit` or `switch_mode`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Move => "move",
            Self::Search => "search",
            Self::Execute => "execute",
            Self::Think => "think",
            Self::Fetch => "fetch",
            Self::SwitchMode => "switch_mode",
            Self::Other => "other",
        }
    }

    /// The kind `name` names, as ACP writes it, if any.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether a call of the kind changes files: edits, deletes or moves
    /// them.
    #[must_use]
    pub fn changes_files(self) -> bool {
        matches!(self, Self::Edit | Self::Delete | Self::Move)
    }
}

impl From<AcpToolKind> for ToolKind {
    fn from(kind: AcpToolKind) -> Self {
        match kind {
            AcpToolKind::Read => Self::Read,
            AcpToolKind::Edit => Self::Edit,
            AcpToolKind::Delete => Self::Delete,
            AcpToolKind::Move => Self::Move,
            AcpToolKind::Search => Self::Search,
            AcpToolKind::Execute => Self::Execute,
            AcpToolKind::Think => Self::Think,
            AcpToolKind::Fetch => Self::Fetch,
            AcpToolKind::SwitchMode => Self::SwitchMode,
            _ => Self::Other,
        }
    }
}

/// How a tool call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolCallResult {
    Completed,
    Failed,
    /// The turn was cancelled before the call ended.
    Cancelled,
}

/// A request from the agent for permission to run a tool call. Answer it with
/// [`PermissionRequest::answer`]; the agent waits until then.
pub struct PermissionRequest {
    // Boxed so that an `Update` stays small whichever variant it holds.
    request: Box<RequestPermissionRequest>,
    responder: Box<Responder<RequestPermissionResponse>>,
    options: Vec<PermissionOption>,
    /// What the request, or else the tool call's news before it, says of
    /// the call.
    known: Known,
}

impl PermissionRequest {
    fn new(
        request: RequestPermissionRequest,
        responder: Responder<RequestPermissionResponse>,
    ) -> Self {
        let options = request
            .options
            .iter()
            .map(|option| PermissionOption {
                name: option.name.clone(),
                kind: PermissionKind::from(option.kind),
            })
            .collect();
        let fields = &request.tool_call.fields;
        let known = Known {
            title: fields.title.clone(),
            kind: fields.kind.map(ToolKind::from),
            locations: fields.locations.clone().map_or_default(paths),
        };
        Self {
            request: Box::new(request),
            responder: Box::new(responder),
            options,
            known,
        }
    }

    /// Takes what the request leaves out of the call from what its news
    /// before told, `known`.
    fn fill(&mut self, known: &Known) {
        if self.known.title.is_none() {
            self.known.title.clone_from(&known.title);
        }
        if self.known.kind.is_none() {
            self.known.kind = known.kind;
        }
        if self.known.locations.is_empty() {
            self.known.locations.clone_from(&known.locations);
        }
    }

    /// The id of the tool call, the same as in its [`ToolCall`]s.
    #[must_use]
    pub fn tool_call_id(&self) -> String {
        self.request.tool_call.tool_call_id.to_string()
    }

    /// The title of the tool call, if the agent gave one, here or in the
    /// call's news before.
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.known.title.as_deref()
    }

    /// What kind of tool the call is, if the agent said, here or in the
    /// call's news before.
    #[must_use]
    pub fn kind(&self) -> Option<ToolKind> {
        self.known.kind
    }

    /// The files the call works on, as the agent said, here or in the
    /// call's news before: none when it did not say.
    #[must_use]
    pub fn locations(&self) -> &[PathBuf] {
        &self.known.locations
    }

    /// What the call is given, as the request itself carries it, in a
    /// shape of the agent's own: none when the request leaves it out.
    #[must_use]
    pub fn raw_input(&self) -> Option<&serde_json::Value> {
        self.request.tool_call.fields.raw_input.as_ref()
    }

    /// The `_meta` of the request's tool call, which ACP leaves to each
    /// agent: none when the request has none.
    #[must_use]
    pub fn meta(&self) -> Option<&Meta> {
        self.request.tool_call.meta.as_ref()
    }

    /// What the tool call is about to do, if the agent tells it here; it
    /// may have told it in the call's [`ToolCall`]s instead.
    #[must_use]
    pub fn content(&self) -> Option<Vec<ToolCallContent>> {
        self.request
            .tool_call
            .fields
            .content
            .clone()
            .map(translate_content)
    }

    /// The answers the agent offers.
    #[must_use]
    pub fn options(&self) -> &[PermissionOption] {
        &self.options
    }

    /// Sends `answer` to the agent.
    ///
    /// # Errors
    ///
    /// Returns an error if `answer` selects an option that does not exist,
    /// or if the connection fails.
    pub fn answer(self, answer: PermissionAnswer) -> anyhow::Result<()> {
        let outcome = match answer {
            PermissionAnswer::Select(index) => {
                let option = self
                    .request
                    .options
                    .get(index)
                    .with_context(|| format!("there is no option {index}"))?;
                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                    option.option_id.clone(),
                ))
            }
            PermissionAnswer::Cancel => RequestPermissionOutcome::Cancelled,
        };
        self.responder
            .respond(RequestPermissionResponse::new(outcome))?;
        Ok(())
    }
}

/// One of the answers to a permission request.
pub struct PermissionOption {
    pub name: String,
    pub kind: PermissionKind,
}

/// What choosing a permission option means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    /// A kind newer than this version of Cox knows.
    Other,
}

impl From<PermissionOptionKind> for PermissionKind {
    fn from(kind: PermissionOptionKind) -> Self {
        match kind {
            PermissionOptionKind::AllowOnce => Self::AllowOnce,
            PermissionOptionKind::AllowAlways => Self::AllowAlways,
            PermissionOptionKind::RejectOnce => Self::RejectOnce,
            PermissionOptionKind::RejectAlways => Self::RejectAlways,
            _ => Self::Other,
        }
    }
}

/// An answer to a permission request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionAnswer {
    /// Choose the option at this index in [`PermissionRequest::options`].
    Select(usize),
    /// Decline to choose; the agent treats the tool call as not allowed.
    Cancel,
}

/// Why a turn ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    MaxTokens,
    MaxTurnRequests,
    Refusal,
    Cancelled,
    /// A reason newer than this version of Cox knows.
    Other,
}

impl From<AcpStopReason> for StopReason {
    fn from(reason: AcpStopReason) -> Self {
        match reason {
            AcpStopReason::EndTurn => Self::EndTurn,
            AcpStopReason::MaxTokens => Self::MaxTokens,
            AcpStopReason::MaxTurnRequests => Self::MaxTurnRequests,
            AcpStopReason::Refusal => Self::Refusal,
            AcpStopReason::Cancelled => Self::Cancelled,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_servers_environment_sets_and_where_in_an_address_it_connects_is_not_logged() {
        let server = AcpMcpServer::from(McpServer {
            name: "github".to_owned(),
            command: "/bin/npx".into(),
            args: vec![
                "-y".to_owned(),
                "--wsEndpoint".to_owned(),
                "ws://127.0.0.1:4000/devtools/browser/st4ge".to_owned(),
                "--url=https://mcp.example/?key=qu3ry".to_owned(),
                "http://127.0.0.1:9/".to_owned(),
            ],
            env: vec![("GITHUB_TOKEN".to_owned(), "ghp_s3cret".to_owned())],
        });
        for method in HANDS_SERVERS {
            let request = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": method,
                "params": { "cwd": "/work", "mcpServers": [server] },
            });

            let said = logged(&request.to_string()).into_owned();

            assert!(!said.contains("ghp_s3cret"), "{said}");
            assert!(said.contains("GITHUB_TOKEN"), "{said}");
            assert!(!said.contains("st4ge") && !said.contains("qu3ry"), "{said}");
            for kept in [
                "--wsEndpoint",
                "ws://127.0.0.1:4000/…",
                "--url=https://mcp.example/…",
                "http://127.0.0.1:9/\"",
            ] {
                assert!(said.contains(kept), "{kept}: {said}");
            }
            assert!(
                said.contains("/bin/npx") && said.contains("/work"),
                "{said}"
            );
        }
        let prompt = r#"{"jsonrpc":"2.0","id":2,"method":"session/prompt","params":{"text":"\"mcpServers\" ghp_s3cret"}}"#;
        assert_eq!(logged(prompt), prompt, "what the human typed stays whole");
    }

    #[test]
    fn a_turn_failed_on_a_usage_limit_is_told_apart_with_what_it_says() {
        let mut error = agent_client_protocol::Error::internal_error()
            .data(serde_json::json!({ "errorKind": "rate_limit" }));
        "Internal error: You've hit your limit · resets 3pm".clone_into(&mut error.message);
        let limit = anyhow::Error::new(error).context("the turn");
        assert!(limited(&limit));
        assert_eq!(said(&limit), "You've hit your limit · resets 3pm");

        let other = anyhow::Error::new(
            agent_client_protocol::Error::internal_error()
                .data(serde_json::json!({ "errorKind": "server_error" })),
        );
        assert!(!limited(&other));
        assert!(!limited(&anyhow::anyhow!("lost")));
        assert_eq!(said(&anyhow::anyhow!("lost")), "lost");
    }

    #[test]
    fn an_ask_to_log_in_says_why_when_the_agent_says_more_than_its_code() {
        let asks = |message: &str, data: Option<serde_json::Value>| {
            let mut error = agent_client_protocol::Error::auth_required();
            message.clone_into(&mut error.message);
            error.data = data;
            login_refusal(&anyhow::Error::new(error).context("the session"))
        };
        assert_eq!(asks("Authentication required", None), None);
        assert_eq!(asks("", None), None);
        assert_eq!(
            asks("Set GOOGLE_CLOUD_PROJECT.", None).as_deref(),
            Some("Set GOOGLE_CLOUD_PROJECT.")
        );
        assert_eq!(
            asks("Authentication required", Some("the key expired".into())).as_deref(),
            Some("the key expired")
        );
        assert_eq!(
            asks("No account", Some(serde_json::json!({ "plan": "free" }))).as_deref(),
            Some(r#"No account: {"plan":"free"}"#)
        );
        assert_eq!(login_refusal(&anyhow::anyhow!("lost")), None);
    }

    #[test]
    fn a_tool_call_keeps_its_kind_to_its_end() {
        let mut tool_calls = ToolCalls::default();
        let id = ToolCallId::new("call-1");
        let told = |kind| Known {
            title: None,
            kind,
            locations: Vec::new(),
        };

        let started = follow_tool_call(
            &mut tool_calls,
            id.clone(),
            Known {
                title: Some("cargo test".to_owned()),
                ..told(Some(ToolKind::Execute))
            },
            None,
            Some(ToolCallStatus::InProgress),
        );
        let ended = follow_tool_call(
            &mut tool_calls,
            id,
            told(None),
            None,
            Some(ToolCallStatus::Completed),
        );

        assert_eq!(started.and_then(|call| call.kind), Some(ToolKind::Execute));
        let ended = ended.expect("the end shows");
        assert_eq!(ended.kind, Some(ToolKind::Execute));
        assert_eq!(ended.title.as_deref(), Some("cargo test"));
    }

    #[test]
    fn news_of_a_tool_call_that_ended_starts_no_call() {
        let mut tool_calls = ToolCalls::default();
        let id = ToolCallId::new("compact");
        let told = |title: Option<&str>| Known {
            title: title.map(str::to_owned),
            kind: None,
            locations: Vec::new(),
        };
        let mut news = |title, content, status| {
            follow_tool_call(&mut tool_calls, id.clone(), told(title), content, status)
        };

        news(
            Some("Compact conversation"),
            None,
            Some(ToolCallStatus::InProgress),
        );
        news(None, None, Some(ToolCallStatus::Completed));
        // As `claude-agent-acp` tells what the compaction saved, in
        // `_meta` alone.
        assert!(news(None, None, None).is_none(), "the call starts again");

        let shown = news(None, Some(Vec::new()), None).expect("new content shows");
        assert_eq!(shown.result, Some(ToolCallResult::Completed));
        assert_eq!(shown.title.as_deref(), Some("Compact conversation"));
    }

    #[test]
    fn a_quote_goes_as_a_resource_to_an_agent_that_embeds() {
        let block = quote_block("file:///a.rs#L2-3".to_owned(), "b\nc".to_owned(), true);
        let ContentBlock::Resource(resource) = block else {
            panic!("a resource: {block:?}");
        };
        let EmbeddedResourceResource::TextResourceContents(text) = resource.resource else {
            panic!("text");
        };
        assert_eq!(text.uri, "file:///a.rs#L2-3");
        assert_eq!(text.text, "b\nc");
    }

    #[test]
    fn a_quote_goes_as_fenced_text_to_an_agent_that_does_not_embed() {
        let block = quote_block("cox://terminal".to_owned(), "a ```b```".to_owned(), false);
        let ContentBlock::Text(text) = block else {
            panic!("text: {block:?}");
        };
        assert_eq!(text.text, "From cox://terminal:\n\n````\na ```b```\n````");
    }

    #[test]
    fn a_picture_goes_whole_to_an_agent_that_takes_images() {
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().join("picture.jpg");
        std::fs::write(&path, b"jpeg").unwrap();
        let block = picture_block(&path, "image/jpeg", true);
        let ContentBlock::Image(image) = block else {
            panic!("an image: {block:?}");
        };
        assert_eq!(image.data, STANDARD.encode(b"jpeg"));
        assert_eq!(image.mime_type, "image/jpeg");
        assert_eq!(image.uri, Some(file_uri(&path)));
    }

    #[test]
    fn a_picture_goes_as_a_link_to_an_agent_that_does_not_take_images() {
        let block = picture_block(Path::new("/kept/1.webp"), "image/webp", false);
        let ContentBlock::ResourceLink(link) = block else {
            panic!("a link: {block:?}");
        };
        assert_eq!(link.name, "1.webp");
        assert_eq!(link.uri, "file:///kept/1.webp");
        assert_eq!(link.mime_type.as_deref(), Some("image/webp"));
    }
}
