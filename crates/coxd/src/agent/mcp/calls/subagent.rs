//! Subagents as chats of their own: `agent`, which takes the place of the
//! agent's own tool for subagents (Claude Code's `Agent`, or `Task`), with
//! its arguments, so that a skill that hands work to subagents hands it to
//! chats the human sees under this one, and can step into,
//! `agent_report`, which waits for a subagent's report,
//! `agent_continue`, which has a subagent go on in its own chat, with the
//! context it has, rather than another start the work anew, and
//! `agent_stop`, which stops one, its chat staying open to go on.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cox_core::goal::Goal;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::agent::mcp::{ChatRequest, OpenedChat, Stopped, Subagent, Took, Waited, Went, Within};
use crate::agent::setup::{Policy, Setup, StageUse, Withheld};
use crate::chat::handover::Brief;
use crate::chat::sketch::Sketch;
use crate::chat::waits::Wait;

pub(super) const AGENT: &str = crate::agent::mcp::AGENT_TOOL;
pub(super) const AGENT_REPORT: &str = "agent_report";
pub(super) const AGENT_CONTINUE: &str = "agent_continue";
pub(super) const AGENT_STOP: &str = "agent_stop";

/// How long `agent_stop` waits for a subagent it stopped to end its turn:
/// past [`crate::daemon::chat::STOP_WAIT`], when Cox ends an agent that
/// did not stop, and short enough not to hold a chat that hands its work
/// off (see [`HANDS_OFF_WAIT`]).
const STOP_REPORT_WAIT: Duration = Duration::from_secs(20);

/// What every tool for subagents says of the agent's own tools, which
/// do not reach a subagent Cox runs: an agent that cannot tell its
/// subagent from the sessions those list messages them all.
const NOT_CLAUDES_OWN: &str = "Cox subagents are not Claude Code tasks or sessions: \
    TaskStop, SendMessage and ListAgents do not reach them, so never use those, or message other \
    sessions, about one.";

/// How long `agent_report` waits for a subagent in a chat that hands its
/// work off (see [`crate::daemon::hands_off`]): long enough for a quick
/// subagent to report in the turn, short enough that a line the human
/// sends meanwhile, which the agent takes only once the call ends, is not
/// left waiting. Cox tells the agent the report once it ends either way.
pub(super) const HANDS_OFF_WAIT: Duration = Duration::from_secs(30);

/// What the agent learns first of `agent` in a session whose own tools
/// for subagents are turned off for it to take their place (see
/// [`crate::daemon::session_meta`]): an agent that reaches for one of
/// those, as a skill says to, finds no such tool, and may take it that it
/// cannot run subagents, and do the work itself, in the human's way.
const IN_PLACE_OF_AGENT: &str = "The Agent and Task tools are not in this session: this \
    tool, mcp__cox__agent, takes their place, so that the human sees each subagent. Wherever \
    a skill or an instruction says to use Agent or Task, or to spawn a subagent, call this \
    instead, with the same arguments, `subagent_type` included, rather than doing the work \
    yourself.";

/// Has the agent learn of `tool`, `agent`, as taking the place of its own
/// tools for subagents: told so first, and loaded always, rather than
/// found only when the agent searches for it, as Claude Code defers the
/// tools of an MCP server, so that an agent that looks for its own sees
/// it.
pub(super) fn in_place_of_agent(tool: &mut Value) {
    let description = tool["description"].as_str().unwrap_or_default();
    tool["description"] = Value::String(format!("{IN_PLACE_OF_AGENT} {description}"));
    tool["_meta"] = json!({ "anthropic/alwaysLoad": true });
}

/// Where `agent` opens a subagent's chat, as a chat is told it: in its
/// own project.
const OPENS_HERE: &str = "in a chat Cox opens in this project, under this one in the human's list";

/// Where it opens one for the standing thread, which is in no project.
const OPENS_THERE: &str = "in a chat Cox opens in the project you name as `project`, listed \
    there as any of its chats";

/// Where a subagent's chat works, as a chat is told it.
const WORKS_HERE: &str = "The chat works in the same folder as this one";

/// Where one the standing thread opens works.
const WORKS_THERE: &str = "The chat works in its project's folder, as that project's other \
    chats do";

/// What the thread is told of the human's habits where it writes what a
/// chat it opens is to do.
const KEEPS_HABITS: &str = "Keep to the human's habits, as Cox tells them with your lines, \
    in what you give here.";

/// Makes `tool`, the one that runs a subagent, the standing thread's:
/// it opens the chat in a project, which it has to name, since the thread
/// is in none, and it keeps to the human's habits in what it hands on.
pub(super) fn in_a_project(tool: &mut Value) {
    let description = tool["description"].as_str().unwrap_or_default();
    tool["description"] = Value::String(
        description
            .replace(OPENS_HERE, OPENS_THERE)
            .replace(WORKS_HERE, WORKS_THERE),
    );
    tool["inputSchema"]["properties"]["project"] = json!({
        "type": "string",
        "description": "The project the chat opens in, by its name as you were told the \
            projects. The chat works there, told that project's instructions, and you hear \
            its report as you hear any subagent's. What you do not allow it, it asks the \
            human in its own chat, as any chat of that project does.",
    });
    if let Some(required) = tool["inputSchema"]["required"].as_array_mut() {
        required.push(json!("project"));
    }
    // Read as its agent writes the prompt, which is where a habit of how
    // work is handed on is kept to or missed.
    let prompt = &mut tool["inputSchema"]["properties"]["prompt"]["description"];
    *prompt = json!(format!(
        "{} {KEEPS_HABITS}",
        prompt.as_str().unwrap_or_default()
    ));
}

/// The tool that runs a subagent, as the agent learns of it.
#[expect(clippy::too_many_lines, reason = "its arguments, one after another")]
pub(super) fn agent_tool() -> Value {
    json!({
        "name": AGENT,
        "description": "Runs a subagent: another agent, with a context of its own, {OPENS}, which does the \
            work in `prompt` and reports what it found. It takes the place of the Agent tool \
            in this session: use it wherever a skill or an instruction says to spawn a \
            subagent, a Task or an Agent, with the same arguments. The human sees the \
            subagent's chat, its conversation and its stage, and can step in. Without \
            `run_in_background`, it waits for the subagent to end its turn and answers its \
            report; with it, it answers at once the title the chat goes by in the human's \
            list, and Cox tells you the report unasked, in a line of its own once your turn \
            is not running, unless agent_report, giving that title, waited for it first. \
            Name a subagent to the human by its title, as they see it. It always opens a new \
            chat, which starts from nothing: to go on with work you handed a subagent \
            before, as to follow up on its report, or to resume it once it was stopped or cut \
            off, use agent_continue, which has that subagent go on in its own chat, with what \
            it did so far; run a new one only for new work. To stop one, call agent_stop, \
            giving its title. {NOT_CLAUDES_OWN} The subagent's chat talks to the agent this chat \
            talks to, or to the one the human's settings name for subagents, unless `agent` \
            names another, as when the human asks for the work to go to one. {WORKS}, so two that change files at once may collide, unless \
            `worktree` or `sketch` gives it a folder of its own. Beside the Agent tool's arguments, \
            Cox's own say how the subagent is set up: `context` is told to it after the \
            project's instructions; `tools` names which of Cox's tools it gets, all of them \
            unless given; `stage` is \"look\" to keep it from driving the pages of its \
            stage, or \"drive\" (the default); `allow` and `reject` are patterns of the \
            titles of its permission requests, as they show in the conversation, which Cox \
            answers in the human's place, once each, with `*` for any run of characters (a \
            title both match is rejected, and the human is asked about the rest). It may \
            do no more than this chat: it gets only the tools this chat gets, drives its \
            stage only if this chat does, rejects what this chat's setup rejects too, and \
            allows only a pattern this chat's setup allows as written, or covers with `*` \
            or a kind and `:*`; a chat the human set up with nothing allows nothing, and \
            the answer says what was held back. `goal` is what the subagent works until it \
            is met, as a goal the human sets: `$ ` and a shell command, which has to pass, \
            or words, which an agent judges; `sketch` has it work in a folder of its own, \
            apart from the project, and change and test its files there without asking the \
            human: \"project\", a Git worktree of the project's last commit, to try a \
            change to the project, or \"empty\", an empty Git repository, to try something \
            from nothing; `directory` names the project's directory a sketch from the \
            project is of, when the project has several repositories. `worktree` has Cox \
            make a Git worktree of one of the project's directories, on a branch, in \
            `worktrees` in the project's folder, for the subagent to work in from the start, \
            as for work that goes on to a pull request; Cox takes it away once the subagent \
            is done and it holds nothing that is not elsewhere, and makes it again if the \
            subagent goes on with agent_continue. `machine` runs the subagent on another \
            machine the human listed in Cox's settings, in place of this one, with \
            `worktree`, which it needs: its agent and its commands run there, and go on \
            while this machine sleeps; it has no stage and gets only Cox's `run_command`; \
            its branch comes back to this machine's repository as `cox-<machine>/<branch>` \
            each time it ends a turn. When that machine cannot be reached, agent fails at \
            once and opens nothing."
            .replace("{NOT_CLAUDES_OWN}", NOT_CLAUDES_OWN)
            .replace("{OPENS}", OPENS_HERE)
            .replace("{WORKS}", WORKS_HERE),
        "inputSchema": {
            "type": "object",
            "properties": {
                "description": {
                    "type": "string",
                    "description": "A short title for the work, which the subagent's chat \
                        goes by in the human's list. When the work is a step of your plan, \
                        the step's own words, which the human's Activity page shows the \
                        chat under.",
                },
                "prompt": {
                    "type": "string",
                    "description": "What the subagent is to do: its first line.",
                },
                "subagent_type": {
                    "type": "string",
                    "description": "The kind of subagent, as the Agent tool takes it, such as \
                        \"general-purpose\", one defined in an agents folder, or a plugin's \
                        \"plugin:name\". Its definition is told to the subagent.",
                },
                "model": {
                    "type": "string",
                    "description": "The model the subagent runs with, as the Agent tool takes \
                        it, such as \"opus\" or \"sonnet\", with an effort after it if you \
                        will, as \"opus xhigh\". It is set when the subagent's agent offers \
                        it; the answer says when it does not.",
                },
                "agent": {
                    "type": "string",
                    "description": "The agent the subagent's chat talks to, of those Cox \
                        knows, by its name as the human sees it, such as \"Claude Agent\", \
                        whatever the case, or by its id: the one the human's settings name \
                        for subagents, or else the one this chat talks to, unless given. \
                        Give it only when the human, or your instructions, ask for an \
                        agent. When Cox knows none of that name, the call fails, and says \
                        which it knows. `model` is then one of that agent's.",
                },
                "run_in_background": {
                    "type": "boolean",
                    "description": "Whether to answer at once, with the title of the \
                        subagent's chat, rather than its report.",
                },
                "context": {
                    "type": "string",
                    "description": "What the subagent is told after the project's \
                        instructions, ahead of the prompt, to keep to for the whole session.",
                },
                "tools": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The tools of Cox's own the subagent gets, by name.",
                },
                "stage": {
                    "type": "string",
                    "enum": ["drive", "look"],
                    "description": "Whether the subagent gets the tools that drive its \
                        stage's pages, or only shows the human things there.",
                },
                "allow": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Patterns of the permission requests to allow once in \
                        the human's place: of their titles, as the agent titles its calls, \
                        where * stands for any run of characters, or, after the name of one \
                        of ACP's kinds of tool (read, edit, delete, move, search, execute, \
                        think, fetch, switch_mode, other) and a colon, of the titles of the \
                        calls of that kind, such as \"read:*\", \"search:*\" or \
                        \"execute:cargo test*\". Only the patterns this chat's own setup \
                        allows are kept.",
                },
                "reject": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Patterns of the permission requests to reject once in \
                        the human's place, written as for allow, such as \"edit:*\" or \
                        \"execute:git push*\"; a request both match is rejected.",
                },
                "goal": {
                    "type": "string",
                    "description": "What the subagent works until it is met: \"$ \" and a \
                        shell command, which has to pass, or words, which an agent judges.",
                },
                "worktree": {
                    "type": "object",
                    "description": "The worktree Cox makes for the subagent to work in: \
                        `directory`, the project's directory it is of; `branch`, which it \
                        checks out, made from `from` unless there is one of that name \
                        already; `from`, the commit it starts from, the remote's default \
                        branch unless given.",
                    "properties": {
                        "directory": { "type": "string" },
                        "branch": { "type": "string" },
                        "from": { "type": "string" },
                    },
                    "required": ["directory"],
                },
                "directory": {
                    "type": "string",
                    "description": "The project's directory a `sketch` from \"project\" is a \
                        worktree of, when the project has several repositories.",
                },
                "machine": {
                    "type": "string",
                    "description": "The machine the subagent runs on, by its name in the \
                        human's settings, in place of this one. It needs `worktree`, with a \
                        `branch`, and has no stage.",
                },
                "sketch": {
                    "type": "string",
                    "enum": ["project", "empty"],
                    "description": "What the subagent starts from when it tries the work out \
                        in a folder of its own, apart from the project: the project's last \
                        commit, or nothing.",
                },
            },
            "required": ["description", "prompt"],
        },
    })
}

/// The tool that waits for a subagent's report, as the agent learns of it.
pub(super) fn agent_report_tool() -> Value {
    json!({
        "name": AGENT_REPORT,
        "description": "Waits for a subagent you ran with agent, or a sketch you opened, to \
            end its turn, or to come to ask the human, and answers what it last said, its \
            report, or what it asks. One that is not at work answers at once. Cox tells you \
            the report of a subagent you ran in the background unasked, once your turn is not \
            running: use this to wait for one before you go on, or to read a report Cox cut \
            short in full. Stop one with agent_stop, and have it go on with agent_continue.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "The title agent answered for the subagent's chat, as \
                        the human sees it in the list.",
                },
                "chat": {
                    "type": "integer",
                    "description": "The number agent answered for the subagent's chat, the one \
                        read_chat takes and the chat list shows, in \
                        place of `title` when two of your subagents share a title.",
                },
            },
        },
    })
}

/// Makes `tool`, the one that has a subagent go on, the standing
/// thread's: it sends a line to any chat of the projects too, which is
/// how the thread passes word to work it did not open.
pub(super) fn to_any_chat(tool: &mut Value) {
    let description = tool["description"].as_str().unwrap_or_default();
    tool["description"] = Value::String(format!(
        "{description} It also passes word to a chat you did not open, one the human opened \
         too, in any project: give its number as `chat`, as the projects told you or the \
         human named it. The line enters that chat marked as passed on by you, so that the \
         human sees who said it, and its agent takes it as its next turn; one marked done \
         is reopened by it. Such a chat at work takes the line as a subagent does, into \
         its turn or once that ends, and the answer says which. One waiting for the human \
         is sent nothing, and the answer says so: tell the human the line did not go, or \
         send it once they answered. Cox tells you no report of a chat you did not open, \
         and the call does not wait for it: read what it replied with read_chat."
    ));
    tool["inputSchema"]["properties"]["chat"]["description"] = json!(
        "The chat's number: the one agent answered for a subagent of yours, in place of \
         `title` when two share a title, or, for a chat you did not open, the one the \
         projects told you, which read_chat takes."
    );
}

/// The tool that has a subagent go on, as the agent learns of it.
pub(super) fn agent_continue_tool() -> Value {
    json!({
        "name": AGENT_CONTINUE,
        "description": "Has a subagent you ran with agent go on in its own chat, the same \
            one in the human's list, with what it did and was told so far: sends it `prompt` \
            as its next line. Use it, not agent, to resume or follow up on work you handed a \
            subagent before: when the human asks you to resume work that was stopped or cut \
            off, as by Cox restarting, to answer what its report asks, or to have it do more \
            of the same; run a new subagent with agent only for new work. A subagent cut off \
            starts again on its own session, and one that was archived comes back to the \
            list. One at work still takes the line too, without being cut off, so use it \
            to tell a subagent something while it works, as a correction or what you \
            learned since: the line goes into the turn it takes, when its agent takes lines \
            so, as Claude Code does, or else Cox holds it and sends it once the subagent \
            waits for a line, the lines held going in the order you sent them; the answer \
            says which. A line held does not go if the subagent is stopped or closes \
            first. One report comes, of the turn that took the line. One waiting for the \
            human is sent nothing, as their answer comes first: wait for its report, then \
            continue it. Without `run_in_background`, it waits for the turn that takes the \
            line to end and answers its report; with it, it answers at once how the line \
            went, and Cox tells you the report unasked, as for agent. To stop one at work, \
            call agent_stop.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "The subagent's chat, by its title as the human sees it \
                        in the list now.",
                },
                "chat": {
                    "type": "integer",
                    "description": "The number agent answered for the subagent's chat, the one \
                        read_chat takes and the chat list shows, in \
                        place of `title` when two of your subagents share a title.",
                },
                "prompt": {
                    "type": "string",
                    "description": "What the subagent is to do next, as a line to it: it \
                        has the context of its work so far, so say only what is new, as \
                        \"Go on from where you were cut off\".",
                },
                "run_in_background": {
                    "type": "boolean",
                    "description": "Whether to answer at once, rather than with its report.",
                },
            },
            "required": ["prompt"],
        },
    })
}

/// The tool that stops a subagent, as the agent learns of it.
pub(super) fn agent_stop_tool() -> Value {
    json!({
        "name": AGENT_STOP,
        "description": format!("Stops a subagent you ran with agent, as the human's stop \
            button does: its turn, even one waiting for the human, whose question goes, or, \
            once its turn ended, what it still runs in the background. Its chat stays open in \
            the human's list, with what it did so far: have it go on later with \
            agent_continue, and read it with agent_report. It waits for the subagent to stop, \
            and answers what it said before it stopped. One not at work is left as it is. \
            {NOT_CLAUDES_OWN}"),
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "The subagent's chat, by its title as the human sees it \
                        in the list now.",
                },
                "chat": {
                    "type": "integer",
                    "description": "The number agent answered for the subagent's chat, the one \
                        read_chat takes and the chat list shows, in \
                        place of `title` when two of your subagents share a title.",
                },
                "reason": {
                    "type": "string",
                    "description": "Why you stop it, in a few words, which its chat shows \
                        the human.",
                },
            },
        },
    })
}

/// Where the definitions of the kinds of subagent are: the folder of the
/// agent's own settings, as Claude Code's, if there is one, and the
/// project's folder.
pub(super) struct Kinds<'a> {
    pub config: Option<PathBuf>,
    pub project: &'a Path,
}

impl<'a> Kinds<'a> {
    /// The kinds Claude Code defines for the human, in `$CLAUDE_CONFIG_DIR`
    /// or `~/.claude`, and for the project in `project`.
    pub(super) fn of_claude(project: &'a Path) -> Self {
        let config = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|config| !config.is_empty())
            .map(PathBuf::from)
            .or_else(|| crate::home::home().map(|home| home.join(".claude")));
        Self { config, project }
    }

    /// The file that defines the subagent `kind`: a plugin's, as
    /// `plugin:name`, in the plugins' cache, its highest version, or else
    /// the project's, or the human's.
    fn definition(&self, kind: &str) -> Option<PathBuf> {
        let file = format!("{}.md", kind.rsplit(':').next().unwrap_or(kind));
        if let Some((plugin, _)) = kind.split_once(':') {
            let cache = self.config.as_ref()?.join("plugins").join("cache");
            return std::fs::read_dir(cache)
                .ok()?
                .flatten()
                .filter_map(|market| std::fs::read_dir(market.path().join(plugin)).ok())
                .flat_map(Iterator::flatten)
                .map(|version| version.path())
                .filter(|version| version.join("agents").join(&file).is_file())
                .max_by_key(|version| version_of(version))
                .map(|version| version.join("agents").join(&file));
        }
        let project = self.project.join(".claude").join("agents");
        let human = self.config.as_ref().map(|config| config.join("agents"));
        std::iter::once(project)
            .chain(human)
            .map(|folder| folder.join(&file))
            .find(|path| path.is_file())
    }
}

/// The numbers of the version a plugin's folder is named after, as
/// `0.15.36`, to find its highest.
fn version_of(folder: &Path) -> Vec<u64> {
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .split(['.', '-', '+'])
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// The model a definition's front matter names, as `model: opus`, unless
/// it says to inherit the opener's.
fn model_of(definition: &str) -> Option<String> {
    let front = definition.strip_prefix("---")?;
    let (front, _) = front.split_once("\n---")?;
    front.lines().find_map(|line| {
        let model = line
            .strip_prefix("model:")?
            .trim()
            .trim_matches(['"', '\'']);
        (!model.is_empty() && model != "inherit").then(|| model.to_owned())
    })
}

/// What the subagent is told for its whole session, ahead of the
/// opener's own `context`: that it works for another agent, of `kind`,
/// with the kind's `definition`, if it has one.
fn subagent_context(
    kind: Option<&str>,
    definition: Option<&str>,
    description: Option<&str>,
    context: Option<&str>,
) -> String {
    let mut told = String::from("You work as a subagent");
    if let Some(kind) = kind {
        let _ = write!(told, ", of the kind `{kind}`,");
    }
    told.push_str(" for another agent, which handed you the work in your first line");
    if let Some(description) = description {
        let _ = write!(told, " ({description})");
    }
    told.push_str(
        ". Do it, then end your turn with your report: the agent that asked reads what you say \
         last.",
    );
    match (kind, definition) {
        (_, Some(definition)) => {
            told.push_str(" The definition of your kind follows.\n\n");
            told.push_str(definition.trim());
        }
        (Some(_), None) => told.push_str(
            " Your kind is one of the agent's own, with no definition of it to tell you: work \
             as its name says.",
        ),
        (None, None) => {}
    }
    if let Some(context) = context {
        told.push_str("\n\n");
        told.push_str(context);
    }
    told
}

/// The string `arguments` give as `name`, trimmed, unless empty.
fn string(arguments: &Value, name: &str) -> Result<Option<String>, String> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            Ok(Some(text.trim().to_owned()).filter(|text| !text.is_empty()))
        }
        Some(_) => Err(format!("`{name}` is not a string")),
    }
}

/// The strings `arguments` give as `name`.
fn strings(arguments: &Value, name: &str) -> Result<Option<Vec<String>>, String> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`{name}` holds something that is not a string"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(format!("`{name}` is not an array of strings")),
    }
}

/// How the subagent is set up, as Cox's own arguments of `arguments`
/// say, told `context` for its whole session.
fn setup(arguments: &Value, context: String) -> Result<Setup, String> {
    let stage = match string(arguments, "stage")?.as_deref() {
        None | Some("drive") => StageUse::Drive,
        Some("look") => StageUse::Look,
        Some(other) => return Err(format!("`stage` is \"{other}\": say \"drive\" or \"look\"")),
    };
    Ok(Setup {
        context: Some(context),
        tools: strings(arguments, "tools")?,
        stage,
        policy: Policy {
            allow: strings(arguments, "allow")?.unwrap_or_default(),
            reject: strings(arguments, "reject")?.unwrap_or_default(),
            within: None,
        },
        folder: None,
        sketch: None,
    })
}

/// Runs a subagent as `arguments` say: asks the window to open its chat,
/// with the definition of its kind found in `kinds`, and answers its
/// report once its turn ends, or at once, in the background, the title
/// its chat goes by, as it always does for a chat that hands its work
/// off, as `hands_off` says.
pub(super) async fn agent(
    arguments: &Value,
    kinds: &Kinds<'_>,
    hands_off: bool,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let prompt = string(arguments, "prompt")?
        .ok_or("no prompt: say what the subagent is to do as `prompt`")?;
    let description = string(arguments, "description")?;
    let kind = string(arguments, "subagent_type")?;
    let asked_background = match arguments.get("run_in_background") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(background)) => *background,
        Some(_) => return Err("`run_in_background` is not true or false".to_owned()),
    };
    let background = asked_background || hands_off;
    let definition = kind
        .as_deref()
        .and_then(|kind| kinds.definition(kind))
        .and_then(|path| std::fs::read_to_string(path).ok());
    let model = string(arguments, "model")?.or_else(|| definition.as_deref().and_then(model_of));
    let said = string(arguments, "context")?;
    let context = subagent_context(
        kind.as_deref(),
        definition.as_deref(),
        description.as_deref(),
        said.as_deref(),
    );
    let setup = setup(arguments, context)?;
    let goal = string(arguments, "goal")?.as_deref().and_then(Goal::parse);
    let brief = Brief::of(&prompt, said.as_deref(), goal.is_some());
    let sketch = string(arguments, "sketch")?
        .map(|name| Sketch::parse(&name).ok_or("`sketch` is not \"project\" or \"empty\""))
        .transpose()?;
    let directory = string(arguments, "directory")?;
    let worktree = match arguments.get("worktree") {
        None | Some(Value::Null) => None,
        Some(asked @ Value::Object(_)) => Some(super::asked_worktree(asked)?),
        Some(_) => {
            return Err(
                "`worktree` is not an object of `directory`, `branch` and `from`".to_owned(),
            );
        }
    };
    if sketch.is_some() && worktree.is_some() {
        return Err("give `sketch` or `worktree`, not both".to_owned());
    }
    let project = string(arguments, "project")?;
    let within = within(
        string(arguments, "machine")?,
        project.clone(),
        directory,
        worktree,
        sketch,
    )?;
    let away = elsewhere(&within);
    let (answer, opened) = oneshot::channel();
    chats
        .send(ChatRequest::OpenChat {
            text: prompt,
            title: description,
            setup,
            agent: string(arguments, "agent")?.map(String::into_boxed_str),
            model: model.clone().map(String::into_boxed_str),
            goal,
            sketch,
            within: Box::new(within),
            brief: Box::new(brief),
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    let opened = opened
        .await
        .map_err(|_| "the chat closed while the subagent's opened".to_owned())??;
    let (number, name) = (opened.number, &opened.name);
    let mut notes = notes(&opened, sketch, away.is_some());
    notes.extend(away);
    if background {
        let listed = project.map_or_else(
            || "under this one".to_owned(),
            |project| format!("in the project \"{project}\""),
        );
        return Ok(runs_behind(
            &opened,
            &listed,
            model.as_deref(),
            notes,
            hands_off,
        ));
    }
    let waited = wait(number, chats).await?;
    Ok(reported(name, &waited, notes))
}

/// What the agent is told of a subagent it ran in the background, in the
/// chat `opened`, listed as `listed` says, with `model` if it named one,
/// and `notes` of how it was set up; and that it does not wait for it,
/// for a chat that hands its work off, as `hands_off` says.
fn runs_behind(
    opened: &OpenedChat,
    listed: &str,
    model: Option<&str>,
    notes: Vec<String>,
    hands_off: bool,
) -> String {
    let (number, name) = (opened.number, &opened.name);
    let mut told = format!(
        "The subagent works in the chat \"{name}\", {listed}: tell the human of it \
         by that title, as they see it in the list. Cox tells you its report once it \
         ends its turn and your turn is not running; to wait for it sooner, call \
         agent_report, giving that title; to stop it, agent_stop. Its number, {number}, \
         names it to those as `chat`, should another of your subagents share its title, \
         and to read_chat. {NOT_CLAUDES_OWN}"
    );
    if let Some(model) = model {
        let _ = write!(
            told,
            " It runs with the model `{model}` when its agent offers it, and agent_report \
             says when it does not."
        );
    }
    for note in notes {
        let _ = write!(told, " {note}");
    }
    if hands_off {
        told.push_str(
            " This chat talks with the human and hands the work off, so its subagents \
             run in the background: go on with the human, or end your turn, rather than \
             wait for the report.",
        );
    }
    told
}

/// What the agent is told of a subagent that works on another machine, as
/// `within` says, beside its report.
fn elsewhere(within: &Within) -> Option<String> {
    let Within::On { machine, worktree } = within else {
        return None;
    };
    let (directory, branch) = (
        &worktree.directory,
        worktree.branch.as_deref().unwrap_or_default(),
    );
    Some(format!(
        "It runs on `{machine}`, so it has no stage and gets only Cox's tool `run_command`. It \
         goes on there while this machine sleeps. Its commits come here as \
         `cox-{machine}/{branch}` in the directory `{directory}` each time it ends a turn."
    ))
}

/// Where a subagent works: on `machine`, in the worktree `worktree` makes
/// there, or here, in the project named `project` if one is, as
/// `directory`, `worktree` and `sketch` say.
fn within(
    machine: Option<String>,
    project: Option<String>,
    directory: Option<String>,
    worktree: Option<crate::worktrees::Asked>,
    sketch: Option<Sketch>,
) -> Result<Within, String> {
    match (machine, worktree) {
        (Some(_), _) if project.is_some() => Err(
            "a chat in a project you name opens on this machine: give `project` or `machine`, \
             not both"
                .to_owned(),
        ),
        (Some(_), None) => Err(
            "a subagent on another machine works in a worktree there: give `worktree`, with \
             the `branch` its commits come back on"
                .to_owned(),
        ),
        (Some(_), Some(_)) if sketch.is_some() => {
            Err("a subagent on another machine works in a worktree, not a sketch".to_owned())
        }
        (Some(machine), Some(worktree)) => Ok(Within::On { machine, worktree }),
        (None, worktree) => Ok(Within::Here {
            project,
            directory,
            worktree,
        }),
    }
}

/// What the agent that waited for the subagent `name` is told once it
/// stands as `waited`: its report, and `notes` of how it was set up, then
/// that Cox leaves it open, if it is a sketch.
fn reported(name: &str, waited: &Waited, notes: Vec<String>) -> String {
    if let Some(unreachable) = &waited.unreachable {
        return [unreachable_told(name, unreachable)]
            .into_iter()
            .chain(notes)
            .collect::<Vec<_>>()
            .join(" ");
    }
    let told = match (&waited.asking, waited.ended_but(), &waited.said) {
        (Some(asking), _, _) => format!(
            "The subagent \"{name}\" waits for the human to answer: {asking}. Get its report \
             with agent_report, giving its title, once it goes on."
        ),
        (None, Some(but), Some(said)) => {
            format!("The subagent \"{name}\" {but}. It reports:\n\n{said}")
        }
        (None, Some(but), None) => format!("The subagent \"{name}\" {but}. It said nothing."),
        (None, None, Some(said)) => format!("The subagent \"{name}\" reports:\n\n{said}"),
        (None, None, None) => {
            format!("The subagent \"{name}\" ended its turn and said nothing.")
        }
    };
    let mut told = waited.with_ask(name, told);
    let notes: Vec<String> = waited.unoffered.iter().cloned().chain(notes).collect();
    if !notes.is_empty() {
        told.push_str("\n\n");
        told.push_str(&notes.join(" "));
    }
    crate::workflow::left_open(name, waited, waited.with_ci(told))
}

/// What the agent that waits for the subagent `name` is told when it runs
/// on another machine that Cox cannot reach, as `unreachable` says.
fn unreachable_told(name: &str, unreachable: &str) -> String {
    format!(
        "The subagent \"{name}\" {unreachable}. Cox tells you its report once it hears from \
         it and your turn is not running: go on, or end your turn, rather than wait for it."
    )
}

/// Sends the subagent `arguments` name, one this chat ran with `agent`,
/// its next line, `prompt`, starting it again on its session if it was
/// cut off, and answers its report once the turn that takes the line
/// ends, whether the line started it, went into it, or was held for it,
/// or at once, in the background, how the line went, as `agent` does.
pub(super) async fn agent_continue(
    arguments: &Value,
    hands_off: bool,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let subagent = named(arguments)?;
    let prompt = string(arguments, "prompt")?
        .ok_or("no prompt: say what the subagent is to do next as `prompt`")?;
    let background = match arguments.get("run_in_background") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(background)) => *background,
        Some(_) => return Err("`run_in_background` is not true or false".to_owned()),
    } || hands_off;
    let (answer, went_on) = oneshot::channel();
    chats
        .send(ChatRequest::ContinueChat {
            subagent,
            text: prompt,
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    let (number, name, went) = went_on
        .await
        .map_err(|_| "the chat closed while the subagent went on".to_owned())??;
    let took = match went {
        Went::Sent(took) => took,
        Went::Passed { project, took } => {
            let went = match took {
                Took::Started => "went, and shows there".to_owned(),
                Took::Steered => "went into the turn that chat takes, and shows there".to_owned(),
                Took::Held => "is held, as that chat is at work and its agent takes no line \
                               into what it does now: Cox sends it once the chat waits for a \
                               line, unless the chat is stopped or closes first. It enters the \
                               chat then,"
                    .to_owned(),
                Took::Away => "went to the machine that chat works on, where it is at work: it \
                               enters the turn it takes, or the chat once that turn ends,"
                    .to_owned(),
                Took::Owed(queued) => format!("is queued: {queued} It enters the chat"),
            };
            return Ok(format!(
                "Your line for the chat \"{name}\" (chat {number}), of the project \
                 \"{project}\", {went} marked as passed on by you, the human's standing \
                 thread, so that the human sees who said it. You did not open that chat, so \
                 Cox tells you no report of it: read what it replied with read_chat, giving \
                 {number}, once its turn ended. Tell the human the line went, and to which \
                 chat, by its title."
            ));
        }
    };
    let how = match took {
        Took::Started => {
            format!("The subagent \"{name}\" goes on, in its own chat, with what it did so far.")
        }
        Took::Steered => format!(
            "Your line went into the turn the subagent \"{name}\" takes: it was at work, and \
             goes on with the line in the same turn."
        ),
        Took::Held => format!(
            "Your line for the subagent \"{name}\" is held: it is at work, and its agent takes \
             no line into what it does now. Cox sends the line once the subagent waits for \
             one, unless it is stopped or closes first, and it then takes a turn on it."
        ),
        Took::Away => format!(
            "Your line went to the machine the subagent \"{name}\" works on, where it is at \
             work: it takes the line into its turn, or once that turn ends."
        ),
        Took::Owed(queued) => {
            return Ok(format!(
                "The line for the subagent \"{name}\" is queued: {queued} Cox tells you its \
                 report once it ends its turn and your turn is not running."
            ));
        }
    };
    if background {
        let mut told = format!(
            "{how} Cox tells you its report once it ends its turn and your turn is not \
             running; to wait for it sooner, call agent_report, giving that title."
        );
        if hands_off {
            told.push_str(
                " This chat talks with the human and hands the work off, so its subagents \
                 run in the background: go on with the human, or end your turn, rather than \
                 wait for the report.",
            );
        }
        return Ok(told);
    }
    let waited = wait(number, chats).await?;
    Ok(reported(&name, &waited, Vec::new()))
}

/// Stops the subagent `arguments` name, one this chat ran with `agent`,
/// and waits for it to stop, a while at most, to answer what it said
/// before it did, and that its chat stays open to go on.
pub(super) async fn agent_stop(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let subagent = named(arguments)?;
    let reason = string(arguments, "reason")?;
    let (answer, stopping) = oneshot::channel();
    chats
        .send(ChatRequest::StopChat {
            subagent,
            reason,
            answer,
        })
        .map_err(|_| "the chat has closed".to_owned())?;
    let (number, name, stopped) = stopping
        .await
        .map_err(|_| "the chat closed while the subagent stopped".to_owned())??;
    let mut told = match stopped {
        Stopped::Nothing => {
            return Ok(format!(
                "The subagent \"{name}\" is not at work, so nothing was stopped. Read what it \
                 last said with agent_report, or have it go on with agent_continue, giving its \
                 title."
            ));
        }
        Stopped::Turn => format!("The subagent \"{name}\" stopped."),
        Stopped::Background => format!(
            "Cox ended what the subagent \"{name}\" ran in the background, and its agent with \
             it."
        ),
        Stopped::Queued => {
            return Ok(format!(
                "The subagent \"{name}\" runs on a machine Cox cannot reach now, so it is not \
                 stopped yet: Cox stops it once it reaches that machine, and it goes on there \
                 until then."
            ));
        }
    };
    let waited = match tokio::time::timeout(STOP_REPORT_WAIT, wait(number, chats)).await {
        Ok(waited) => Some(waited?),
        Err(_) => None,
    };
    told.push_str(
        " Its chat stays open, with what it did so far: to have it go on, call \
         agent_continue, giving its title.",
    );
    match waited {
        None => told.push_str(
            " It is stopping still: Cox tells you how it stands once it has, and your turn is \
             not running.",
        ),
        Some(Waited {
            reply: Some(reply), ..
        }) => {
            told.push_str(" It last said:\n\n");
            told.push_str(&reply);
        }
        Some(_) => told.push_str(" It said nothing in its last turn."),
    }
    Ok(told)
}

/// What the agent is told of the subagent's chat beside its report: the
/// agent it talks to, when it is not left to be the opener's, the folder
/// it works in, as a sketch, and what it was not given. One that runs on
/// another machine, as `away` says, talks to that agent only where that
/// machine's Cox knows it.
fn notes(opened: &OpenedChat, sketch: Option<Sketch>, away: bool) -> Vec<String> {
    let sketched = sketch.zip(opened.folder.as_ref()).map(|(sketch, folder)| {
        crate::workflow::SKETCH_OPENED.say(&[
            ("folder", &folder.display().to_string()),
            ("from", sketch.what()),
        ])
    });
    let talks = opened.agent.as_ref().map(|agent| {
        if away {
            format!(
                "It talks to the agent `{agent}` if that machine's Cox knows it, or else to \
                 the agent a chat starts with there."
            )
        } else {
            format!("It talks to the agent `{agent}`.")
        }
    });
    talks
        .into_iter()
        .chain(sketched)
        .chain(withheld(&opened.withheld))
        .collect()
}

/// What the agent is told of what a chat it opened was not given, as
/// more than its own chat may do, or `None` when nothing was withheld.
fn withheld(withheld: &Withheld) -> Option<String> {
    let quoted = |items: &[String]| {
        items
            .iter()
            .map(|item| format!("`{item}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut held = Vec::new();
    if !withheld.allow.is_empty() {
        held.push(format!(
            "it does not allow {}, which this chat's setup does not allow, and the human is \
             asked instead",
            quoted(&withheld.allow)
        ));
    }
    match withheld.tools.as_deref() {
        None => {}
        Some([]) => held.push("it gets none of Cox's tools".to_owned()),
        Some(tools) => held.push(format!("it gets only Cox's tools {}", quoted(tools))),
    }
    if withheld.stage {
        held.push("it does not drive its stage".to_owned());
    }
    (!held.is_empty()).then(|| format!("It may do no more than this chat, so {}.", held.join("; ")))
}

/// Waits for the chat that goes by `chat` to end its turn, or to come to
/// wait for the human, and answers how it stands then.
async fn wait(chat: i64, chats: &UnboundedSender<ChatRequest>) -> Result<Waited, String> {
    let (answer, waited) = oneshot::channel();
    let (wait, waited) = Wait::for_subagent(waited);
    chats
        .send(ChatRequest::WaitChat { chat, wait, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    waited
        .await
        .map_err(|_| "the chat closed while waiting".to_owned())?
}

/// The subagent `arguments` name, by its `title`, or else by its number
/// as `chat`.
fn named(arguments: &Value) -> Result<Subagent, String> {
    if let Some(title) = string(arguments, "title")? {
        return Ok(Subagent::Title(title));
    }
    match arguments.get("chat") {
        None | Some(Value::Null) => {
            Err("no subagent: give the title agent answered as `title`".to_owned())
        }
        Some(chat) => chat
            .as_i64()
            .map(Subagent::Number)
            .ok_or_else(|| "`chat` is not a number: give the title as `title`".to_owned()),
    }
}

/// The number and the title of the chat `subagent` names.
async fn find(
    subagent: Subagent,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<(i64, String), String> {
    let (answer, found) = oneshot::channel();
    chats
        .send(ChatRequest::FindSubagent { subagent, answer })
        .map_err(|_| "the chat has closed".to_owned())?;
    found
        .await
        .map_err(|_| "the chat closed while finding the subagent".to_owned())?
}

/// Waits for the subagent's chat `arguments` name to end its turn, or to
/// come to wait for the human, and tells how it stands, and that Cox
/// leaves it open, if it is a sketch, or, past `most`, when given, that
/// it is at work still.
pub(super) async fn agent_report(
    arguments: &Value,
    most: Option<Duration>,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let (chat, name) = find(named(arguments)?, chats).await?;
    let waited = match most {
        None => wait(chat, chats).await?,
        // Past the time, the wait is dropped, and Cox tells the report
        // unasked once it comes, as for one no one waited for.
        Some(most) => match tokio::time::timeout(most, wait(chat, chats)).await {
            Ok(waited) => waited?,
            Err(_) => {
                return Ok(format!(
                    "The subagent \"{name}\" is at work still. This chat talks with the human \
                     and hands the work off, so it does not wait longer: end your turn, or go \
                     on with the human, and Cox tells you its report once it ends and your \
                     turn is not running. Do not call agent_report again to wait for it."
                ));
            }
        },
    };
    if let Some(unreachable) = &waited.unreachable {
        return Ok(unreachable_told(&name, unreachable));
    }
    let mut told = match (&waited.asking, waited.ended_but()) {
        (Some(asking), _) => {
            format!("The subagent \"{name}\" waits for the human to answer: {asking}.")
        }
        (None, Some(but)) => format!("The subagent \"{name}\" {but}."),
        (None, None) => format!("The subagent \"{name}\" ended its turn."),
    };
    match &waited.said {
        Some(said) => {
            told.push_str(" It last said:\n\n");
            told.push_str(said);
        }
        None => told.push_str(" It said nothing."),
    }
    let mut told = waited.with_ask(&name, told);
    if let Some(unoffered) = &waited.unoffered {
        told.push_str("\n\n");
        told.push_str(unoffered);
    }
    Ok(crate::workflow::left_open(
        &name,
        &waited,
        waited.with_ci(told),
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;
    use crate::testing::TempDir;

    /// Answers the window's side of a subagent's run: opens its chat as
    /// `opened`, and answers each wait for it with `stands`, giving back
    /// what the window was asked.
    fn window(
        asked: UnboundedReceiver<ChatRequest>,
        opened: OpenedChat,
        stands: Vec<Waited>,
    ) -> tokio::task::JoinHandle<Vec<ChatRequest>> {
        window_where(asked, opened, stands, Went::Sent(Took::Started))
    }

    /// As [`window`], a line sent the chat going as `went` says.
    fn window_where(
        mut asked: UnboundedReceiver<ChatRequest>,
        opened: OpenedChat,
        stands: Vec<Waited>,
        went: Went,
    ) -> tokio::task::JoinHandle<Vec<ChatRequest>> {
        tokio::spawn(async move {
            let mut heard = Vec::new();
            let mut stands = stands.into_iter();
            while let Some(request) = asked.recv().await {
                let request = match request {
                    ChatRequest::OpenChat {
                        text,
                        title,
                        setup,
                        agent,
                        model,
                        goal,
                        sketch,
                        within,
                        brief,
                        answer,
                    } => {
                        let _ = answer.send(Ok(opened.clone()));
                        let (answer, _) = oneshot::channel();
                        ChatRequest::OpenChat {
                            text,
                            title,
                            setup,
                            agent,
                            model,
                            goal,
                            sketch,
                            within,
                            brief,
                            answer,
                        }
                    }
                    ChatRequest::WaitChat { chat, wait, answer } => {
                        let _ = answer.send(stands.next().ok_or(format!("no chat {chat}")));
                        let (answer, _) = oneshot::channel();
                        ChatRequest::WaitChat { chat, wait, answer }
                    }
                    ChatRequest::FindSubagent { subagent, answer } => {
                        let found = match &subagent {
                            Subagent::Number(number) => Ok((*number, opened.name.clone())),
                            Subagent::Title(title) if *title == opened.name => {
                                Ok((opened.number, title.clone()))
                            }
                            Subagent::Title(title) => Err(format!("none titled {title}")),
                        };
                        let _ = answer.send(found);
                        let (answer, _) = oneshot::channel();
                        ChatRequest::FindSubagent { subagent, answer }
                    }
                    ChatRequest::ContinueChat {
                        subagent,
                        text,
                        answer,
                    } => {
                        let _ = answer.send(Ok((opened.number, opened.name.clone(), went.clone())));
                        let (answer, _) = oneshot::channel();
                        ChatRequest::ContinueChat {
                            subagent,
                            text,
                            answer,
                        }
                    }
                    ChatRequest::StopChat {
                        subagent,
                        reason,
                        answer,
                    } => {
                        let stopped = if reason.as_deref() == Some("idle") {
                            Stopped::Nothing
                        } else {
                            Stopped::Turn
                        };
                        let _ = answer.send(Ok((opened.number, opened.name.clone(), stopped)));
                        let (answer, _) = oneshot::channel();
                        ChatRequest::StopChat {
                            subagent,
                            reason,
                            answer,
                        }
                    }
                    other => other,
                };
                heard.push(request);
            }
            heard
        })
    }

    fn opened(number: i64) -> OpenedChat {
        OpenedChat {
            number,
            name: "Review the parser".to_owned(),
            folder: None,
            withheld: Withheld::default(),
            agent: None,
        }
    }

    async fn call(
        arguments: Value,
        cwd: &Path,
        chats: &UnboundedSender<ChatRequest>,
    ) -> (bool, String) {
        let params = json!({ "name": AGENT, "arguments": arguments });
        let answered = super::super::call(&params, cwd, None, false, &unbounded_channel().0, chats)
            .await
            .unwrap();
        (
            answered["isError"].as_bool().unwrap(),
            answered["content"][0]["text"].as_str().unwrap().to_owned(),
        )
    }

    #[tokio::test]
    async fn measures_what_the_agent_wrote_without_what_cox_joins_to_its_context() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(2), vec![Waited::default()]);
        let kinds = Kinds {
            config: None,
            project: Path::new("/nowhere"),
        };
        let said = json!({
            "description": "Fix it",
            "prompt": "Fix src/main.rs:12.",
            "context": "Change nothing else.",
            "goal": "$ cargo test",
        });

        agent(&said, &kinds, false, &chats).await.unwrap();
        drop(chats);

        let heard = window.await.unwrap();
        let [ChatRequest::OpenChat { brief, setup, .. }, _] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        let wrote = Brief {
            prompt: 19,
            context: 20,
            places: 1,
            goal: true,
        };
        assert_eq!(**brief, wrote);
        let told = setup.context.as_deref().unwrap();
        assert!(told.len() > 20 && told.ends_with("Change nothing else."));
    }

    #[tokio::test]
    async fn runs_a_subagent_of_the_projects_kind_and_answers_its_report() {
        let project = TempDir::new();
        fs::create_dir_all(project.path().join(".claude/agents")).unwrap();
        fs::write(
            project.path().join(".claude/agents/reviewer.md"),
            "---\nname: reviewer\nmodel: sonnet\n---\nRead the diff with fresh eyes.\n",
        )
        .unwrap();
        let (chats, asked) = unbounded_channel();
        let window = window(
            asked,
            OpenedChat {
                folder: Some("/sketches/parser-1".into()),
                withheld: Withheld {
                    tools: Some(vec!["show_file".to_owned()]),
                    ..Withheld::default()
                },
                ..opened(7)
            },
            vec![Waited {
                said: Some("The parser drops the last line.".to_owned()),
                unoffered: Some("The agent offers no model `opus`.".to_owned()),
                ..Waited::default()
            }],
        );

        let (error, told) = call(
            json!({
                "description": "Review the parser",
                "prompt": "Review the parser's changes.",
                "subagent_type": "reviewer",
                "model": "opus",
                "context": "Change nothing.",
                "tools": ["show_file", "run_command"],
                "stage": "look",
                "allow": ["read:*"],
                "reject": ["edit:*"],
                "goal": "$ cargo test",
                "sketch": "project",
            }),
            project.path(),
            &chats,
        )
        .await;

        assert!(!error, "{told}");
        assert_eq!(
            told,
            "The subagent \"Review the parser\" reports:\n\nThe parser drops the last line.\n\nThe agent \
             offers no model `opus`. It is a sketch, working in /sketches/parser-1, a \
             worktree of the project's last commit, apart from the project: read what it made \
             there, and show the human with show_changes, giving that folder. It may do no \
             more than this chat, so it gets only Cox's tools `show_file`."
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [
            ChatRequest::OpenChat {
                text,
                title,
                setup,
                model,
                goal,
                sketch,
                ..
            },
            ChatRequest::WaitChat { chat: 7, .. },
        ] = &heard[..]
        else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(text, "Review the parser's changes.");
        assert_eq!(title.as_deref(), Some("Review the parser"));
        assert_eq!(model.as_deref(), Some("opus"), "the opener's model wins");
        assert_eq!(goal, &Some(Goal::Command("cargo test".to_owned())));
        assert_eq!(sketch, &Some(Sketch::Project));
        assert_eq!(
            setup,
            &Setup {
                context: Some(
                    "You work as a subagent, of the kind `reviewer`, for another agent, which \
                     handed you the work in your first line (Review the parser). Do it, then \
                     end your turn with your report: the agent that asked reads what you say \
                     last. The definition of your kind follows.\n\n---\nname: reviewer\nmodel: \
                     sonnet\n---\nRead the diff with fresh eyes.\n\nChange nothing."
                        .to_owned()
                ),
                tools: Some(["show_file", "run_command"].map(str::to_owned).to_vec()),
                stage: StageUse::Look,
                policy: Policy {
                    allow: vec!["read:*".to_owned()],
                    reject: vec!["edit:*".to_owned()],
                    within: None,
                },
                folder: None,
                sketch: None,
            }
        );
    }

    #[tokio::test]
    async fn asks_for_a_worktree_for_the_subagent_and_not_beside_a_sketch() {
        let project = TempDir::new();
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(4), vec![Waited::default()]);

        let (error, told) = call(
            json!({
                "prompt": "Fix the login.",
                "worktree": { "directory": "app", "branch": "fix/login" },
                "directory": "app",
            }),
            project.path(),
            &chats,
        )
        .await;

        assert!(!error, "{told}");
        drop(chats);
        let heard = window.await.unwrap();
        let [ChatRequest::OpenChat { within, sketch, .. }, ..] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(sketch, &None);
        let Within::Here {
            directory,
            worktree,
            ..
        } = &**within
        else {
            panic!("it works on this machine");
        };
        assert_eq!(directory.as_deref(), Some("app"));
        assert_eq!(
            worktree,
            &Some(crate::worktrees::Asked {
                directory: "app".to_owned(),
                branch: Some("fix/login".to_owned()),
                from: None,
            })
        );

        let (chats, _asked) = unbounded_channel();
        for arguments in [
            json!({ "prompt": "go", "sketch": "project", "worktree": { "directory": "app" } }),
            json!({ "prompt": "go", "worktree": "app" }),
            json!({ "prompt": "go", "worktree": { "branch": "fix" } }),
        ] {
            let (error, _) = call(arguments.clone(), project.path(), &chats).await;
            assert!(error, "{arguments}");
        }
    }

    #[tokio::test]
    async fn answers_the_chat_at_once_in_the_background() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(4), Vec::new());

        let (error, told) = call(
            json!({
                "description": "Review the parser",
                "prompt": "Review it.",
                "subagent_type": "Explore",
                "model": "haiku",
                "run_in_background": true,
            }),
            Path::new("/nowhere"),
            &chats,
        )
        .await;

        assert!(!error, "{told}");
        assert_eq!(
            told,
            "The subagent works in the chat \"Review the parser\", under this one: tell the \
             human of it by that title, as they see it in the list. Cox tells you its report \
             once it ends its turn and your turn is not running; to wait for it sooner, call \
             agent_report, giving that title; to stop it, agent_stop. Its number, 4, names \
             it to those as `chat`, should another of your subagents share its title, and to \
             read_chat. Cox subagents are \
             not Claude Code tasks or sessions: TaskStop, SendMessage and ListAgents do not \
             reach them, so never use those, or message other sessions, about one. It runs with the model `haiku` when \
             its agent offers it, and agent_report says when it does not."
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [ChatRequest::OpenChat { setup, .. }] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(
            setup.context.as_deref(),
            Some(
                "You work as a subagent, of the kind `Explore`, for another agent, which handed \
                 you the work in your first line (Review the parser). Do it, then end your turn \
                 with your report: the agent that asked reads what you say last. Your kind is \
                 one of the agent's own, with no definition of it to tell you: work as its name \
                 says."
            )
        );
    }

    #[tokio::test]
    async fn tells_a_plugins_kind_from_its_highest_version_with_its_model() {
        let config = TempDir::new();
        for (version, says) in [("0.9.0", "old"), ("0.15.36", "new")] {
            let agents = config
                .path()
                .join("plugins/cache/market/pstack")
                .join(version)
                .join("agents");
            fs::create_dir_all(&agents).unwrap();
            fs::write(
                agents.join("poteto-agent.md"),
                format!("---\nmodel: \"opus\"\n---\n{says}"),
            )
            .unwrap();
        }
        let kinds = Kinds {
            config: Some(config.path().to_owned()),
            project: Path::new("/nowhere"),
        };
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(2), vec![Waited::default()]);

        let (told, heard) = (
            agent(
                &json!({
                    "description": "Build it",
                    "prompt": "Build it.",
                    "subagent_type": "pstack:poteto-agent",
                }),
                &kinds,
                false,
                &chats,
            )
            .await,
            {
                drop(chats);
                window.await.unwrap()
            },
        );

        assert_eq!(
            told.as_deref(),
            Ok("The subagent \"Review the parser\" ended its turn and said nothing.")
        );
        let [ChatRequest::OpenChat { setup, model, .. }, _] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(model.as_deref(), Some("opus"));
        assert!(
            setup
                .context
                .as_deref()
                .is_some_and(|context| context.ends_with("---\nmodel: \"opus\"\n---\nnew")),
            "{setup:?}"
        );
    }

    #[tokio::test]
    async fn asks_for_the_agent_named_and_says_which_the_chat_talks_to() {
        let (chats, asked) = unbounded_channel();
        let window = window(
            asked,
            OpenedChat {
                agent: Some("Claude Agent".to_owned()),
                ..opened(4)
            },
            vec![Waited::default()],
        );

        let (error, told) = call(
            json!({ "prompt": "Review it.", "agent": " claude agent ", "model": "opus" }),
            Path::new("/nowhere"),
            &chats,
        )
        .await;

        assert!(!error, "{told}");
        assert_eq!(
            told,
            "The subagent \"Review the parser\" ended its turn and said nothing.\n\nIt talks \
             to the agent `Claude Agent`."
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [ChatRequest::OpenChat { agent, model, .. }, _] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(agent.as_deref(), Some("claude agent"));
        assert_eq!(model.as_deref(), Some("opus"));

        let (chats, _asked) = unbounded_channel();
        let (error, _) = call(
            json!({ "prompt": "go", "agent": 3 }),
            Path::new("/"),
            &chats,
        )
        .await;
        assert!(error, "an agent is named by a string");
    }

    #[tokio::test]
    async fn asks_for_a_prompt_and_arguments_it_knows() {
        let (chats, mut asked) = unbounded_channel();
        for arguments in [
            json!({}),
            json!({ "prompt": " " }),
            json!({ "prompt": "go", "stage": "fly" }),
            json!({ "prompt": "go", "allow": "Read *" }),
            json!({ "prompt": "go", "sketch": true }),
            json!({ "prompt": "go", "sketch": "container" }),
            json!({ "prompt": "go", "run_in_background": "yes" }),
        ] {
            let (error, _) = call(arguments.clone(), Path::new("/"), &chats).await;
            assert!(error, "{arguments}");
        }
        assert!(asked.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_chat_that_hands_its_work_off_runs_its_subagents_in_the_background() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(4), Vec::new());
        let params = json!({ "name": AGENT, "arguments": {
            "description": "Build it",
            "prompt": "Build it.",
            "run_in_background": false,
        } });

        let answered = super::super::call(
            &params,
            Path::new("/nowhere"),
            None,
            true,
            &unbounded_channel().0,
            &chats,
        )
        .await
        .unwrap();

        assert_eq!(
            answered["content"][0]["text"],
            "The subagent works in the chat \"Review the parser\", under this one: tell the \
             human of it by that title, as they see it in the list. Cox tells you its report \
             once it ends its turn and your turn is not running; to wait for it sooner, call \
             agent_report, giving that title; to stop it, agent_stop. Its number, 4, names \
             it to those as `chat`, should another of your subagents share its title, and to \
             read_chat. Cox subagents are \
             not Claude Code tasks or sessions: TaskStop, SendMessage and ListAgents do not \
             reach them, so never use those, or message other sessions, about one. This chat talks with the human and \
             hands the work off, so its subagents run in the background: go on with the human, \
             or end your turn, rather than wait for the report."
        );
        drop(chats);
        let heard = window.await.unwrap();
        assert!(
            !heard
                .iter()
                .any(|request| matches!(request, ChatRequest::WaitChat { .. })),
            "it does not wait"
        );
    }

    #[tokio::test]
    async fn a_chat_that_hands_its_work_off_waits_for_a_report_only_a_while() {
        let (chats, mut asked) = unbounded_channel();
        // The subagent is at work: the window holds the wait.
        let held = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Some(request) = asked.recv().await {
                if let ChatRequest::FindSubagent { answer, .. } = request {
                    let _ = answer.send(Ok((7, "Review the parser".to_owned())));
                    continue;
                }
                held.push(request);
            }
            held
        });

        let told = agent_report(
            &json!({ "title": "Review the parser" }),
            Some(Duration::from_millis(10)),
            &chats,
        )
        .await
        .unwrap();

        assert_eq!(
            told,
            "The subagent \"Review the parser\" is at work still. This chat talks with the \
             human and hands the work off, so it does not wait longer: end your turn, or go on \
             with the human, and Cox tells you its report once it ends and your turn is not \
             running. Do not call agent_report again to wait for it."
        );
        drop(chats);
        let held = held.await.unwrap();
        let [
            ChatRequest::WaitChat {
                chat: 7,
                wait,
                answer,
            },
        ] = &held[..]
        else {
            panic!("the window was asked {} times", held.len());
        };
        assert!(
            answer.is_closed(),
            "the wait is dropped, so the report is told unasked"
        );
        assert!(wait.is_over(), "and is no more of the turn's time");
    }

    #[tokio::test]
    async fn a_call_the_agent_cancels_ends_its_wait() {
        let (chats, mut asked) = unbounded_channel();
        let call = tokio::spawn(async move {
            agent_report(&json!({ "title": "Review the parser" }), None, &chats).await
        });
        // The subagent is at work: the answer is held.
        let (wait, _answer) = loop {
            match asked.recv().await {
                Some(ChatRequest::FindSubagent { answer, .. }) => {
                    let _ = answer.send(Ok((7, "Review the parser".to_owned())));
                }
                Some(ChatRequest::WaitChat { wait, answer, .. }) => break (wait, answer),
                _ => panic!("the call asked for something else than to wait"),
            }
        };
        assert!(!wait.is_over(), "the call waits");

        call.abort();

        assert!(call.await.unwrap_err().is_cancelled());
        assert!(
            wait.is_over(),
            "what the agent does after it gave up on the call is its own work"
        );
    }

    #[tokio::test]
    async fn asks_for_a_subagent_named_by_a_title_it_has_or_a_number() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(7), Vec::new());

        assert_eq!(
            agent_report(&json!({ "title": "Fix the lexer" }), None, &chats).await,
            Err("none titled Fix the lexer".to_owned()),
            "the window's answer of why none is titled so is the agent's"
        );
        assert!(
            agent_report(&json!({ "chat": "seven" }), None, &chats)
                .await
                .is_err(),
            "a number is a number"
        );
        assert!(
            agent_report(&json!({}), None, &chats).await.is_err(),
            "a subagent has to be named"
        );
        drop(chats);
        let heard = window.await.unwrap();
        assert!(
            !heard
                .iter()
                .any(|request| matches!(request, ChatRequest::WaitChat { .. })),
            "it waits for none"
        );
    }

    async fn continues(arguments: Value, chats: &UnboundedSender<ChatRequest>) -> (bool, String) {
        let params = json!({ "name": AGENT_CONTINUE, "arguments": arguments });
        let answered = super::super::call(
            &params,
            Path::new("/work"),
            None,
            false,
            &unbounded_channel().0,
            chats,
        )
        .await
        .unwrap();
        (
            answered["isError"].as_bool().unwrap(),
            answered["content"][0]["text"].as_str().unwrap().to_owned(),
        )
    }

    #[tokio::test]
    async fn continues_a_subagent_in_its_own_chat_and_answers_its_report() {
        let (chats, asked) = unbounded_channel();
        let window = window(
            asked,
            opened(7),
            vec![Waited {
                said: Some("Done, from where I was cut off.".to_owned()),
                ..Waited::default()
            }],
        );

        let told = continues(
            json!({ "title": "Review the parser", "prompt": "Go on." }),
            &chats,
        )
        .await;

        assert_eq!(
            told,
            (
                false,
                "The subagent \"Review the parser\" reports:\n\nDone, from where I was cut off."
                    .to_owned()
            )
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [
            ChatRequest::ContinueChat { subagent, text, .. },
            ChatRequest::WaitChat { chat: 7, .. },
        ] = &heard[..]
        else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(subagent, &Subagent::Title("Review the parser".to_owned()));
        assert_eq!(text, "Go on.");
    }

    #[tokio::test]
    async fn runs_a_subagent_in_the_project_named_and_says_where_it_is_listed() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(4), Vec::new());

        let (error, told) = call(
            json!({
                "project": "shop",
                "description": "Review the parser",
                "prompt": "Review it.",
                "run_in_background": true,
            }),
            Path::new("/nowhere"),
            &chats,
        )
        .await;

        assert!(!error, "{told}");
        assert!(
            told.starts_with(
                "The subagent works in the chat \"Review the parser\", in the project \"shop\": \
                 tell the human of it by that title"
            ),
            "{told}"
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [ChatRequest::OpenChat { within, .. }] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        let Within::Here { project, .. } = &**within else {
            panic!("it opens here: {within:?}");
        };
        assert_eq!(project.as_deref(), Some("shop"));

        // A project named is of this machine.
        let (chats, mut asked) = unbounded_channel();
        let (error, told) = call(
            json!({
                "project": "shop",
                "description": "Review the parser",
                "prompt": "Review it.",
                "machine": "mini",
                "worktree": { "directory": "shop", "branch": "review" },
            }),
            Path::new("/nowhere"),
            &chats,
        )
        .await;
        assert!(error, "{told}");
        assert!(
            told.contains("give `project` or `machine`, not both"),
            "{told}"
        );
        assert!(asked.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_line_passed_to_a_chat_the_agent_did_not_open_is_not_waited_for() {
        let (chats, asked) = unbounded_channel();
        let passed = Went::Passed {
            project: "shop".to_owned(),
            took: Took::Started,
        };
        let window = window_where(asked, opened(359), Vec::new(), passed);

        let told = agent_continue(
            &json!({ "chat": 359, "prompt": "The demo moved to Friday." }),
            false,
            &chats,
        )
        .await
        .unwrap();

        assert_eq!(
            told,
            "Your line for the chat \"Review the parser\" (chat 359), of the project \
             \"shop\", went, and shows there marked as passed on by you, the human's \
             standing thread, so that the human sees who said it. You did not open that \
             chat, so Cox tells you no report of it: read what it replied with read_chat, \
             giving 359, once its turn ended. Tell the human the line went, and to which \
             chat, by its title."
        );
        drop(chats);
        let heard = window.await.unwrap();
        assert!(
            matches!(&heard[..], [ChatRequest::ContinueChat { .. }]),
            "it asks for no report: {} requests",
            heard.len()
        );
    }

    /// What `agent_continue` answers, in the background or not, when the
    /// line for the subagent "Review the parser" went as `went` says, and
    /// whether it waited for the subagent then.
    async fn continued(went: Went, background: bool) -> (String, bool) {
        let (chats, asked) = unbounded_channel();
        let stands = vec![Waited {
            said: Some("Done.".to_owned()),
            ..Waited::default()
        }];
        let window = window_where(asked, opened(7), stands, went);
        let told = agent_continue(
            &json!({ "chat": 7, "prompt": "And the tests.", "run_in_background": background }),
            false,
            &chats,
        )
        .await
        .unwrap();
        drop(chats);
        let heard = window.await.unwrap();
        let waited = heard
            .iter()
            .any(|request| matches!(request, ChatRequest::WaitChat { .. }));
        (told, waited)
    }

    #[tokio::test]
    async fn a_line_for_a_subagent_at_work_is_told_as_it_went_and_its_turn_waited_for() {
        const REPORT: &str = "The subagent \"Review the parser\" reports:\n\nDone.";
        const LATER: &str = " Cox tells you its report once it ends its turn and your turn is \
                             not running; to wait for it sooner, call agent_report, giving that \
                             title.";
        let steered = "Your line went into the turn the subagent \"Review the parser\" takes: \
                       it was at work, and goes on with the line in the same turn.";
        let held = "Your line for the subagent \"Review the parser\" is held: it is at work, \
                    and its agent takes no line into what it does now. Cox sends the line once \
                    the subagent waits for one, unless it is stopped or closes first, and it \
                    then takes a turn on it.";
        let away = "Your line went to the machine the subagent \"Review the parser\" works on, \
                    where it is at work: it takes the line into its turn, or once that turn \
                    ends.";

        for (took, how) in [
            (Took::Steered, steered),
            (Took::Held, held),
            (Took::Away, away),
        ] {
            // In the background, it says at once how the line went.
            assert_eq!(
                continued(Went::Sent(took.clone()), true).await,
                (format!("{how}{LATER}"), false),
                "{took:?}"
            );
            // Otherwise it waits for the turn that takes the line, as for
            // one the line started.
            assert_eq!(
                continued(Went::Sent(took.clone()), false).await,
                (REPORT.to_owned(), true),
                "{took:?}"
            );
        }

        // A line Cox cannot send yet is not waited for.
        let owed = Went::Sent(Took::Owed("Cox cannot reach `mini` now.".to_owned()));
        assert_eq!(
            continued(owed, false).await,
            (
                "The line for the subagent \"Review the parser\" is queued: Cox cannot reach \
                 `mini` now. Cox tells you its report once it ends its turn and your turn is \
                 not running."
                    .to_owned(),
                false
            )
        );
    }

    #[tokio::test]
    async fn a_line_passed_to_a_chat_at_work_is_told_as_it_went_and_not_waited_for() {
        let passed = |took| Went::Passed {
            project: "shop".to_owned(),
            took,
        };

        let (steered, waited) = continued(passed(Took::Steered), false).await;
        assert!(
            steered.starts_with(
                "Your line for the chat \"Review the parser\" (chat 7), of the project \
                 \"shop\", went into the turn that chat takes, and shows there marked as \
                 passed on by you"
            ),
            "{steered}"
        );
        assert!(!waited);

        let (held, waited) = continued(passed(Took::Held), false).await;
        assert!(
            held.starts_with(
                "Your line for the chat \"Review the parser\" (chat 7), of the project \
                 \"shop\", is held, as that chat is at work and its agent takes no line into \
                 what it does now: Cox sends it once the chat waits for a line, unless the \
                 chat is stopped or closes first. It enters the chat then, marked as passed \
                 on by you"
            ),
            "{held}"
        );
        assert!(!waited);
    }

    #[tokio::test]
    async fn continues_a_subagent_in_the_background_by_its_number() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(7), Vec::new());

        let told = continues(
            json!({ "chat": 7, "prompt": "Go on.", "run_in_background": true }),
            &chats,
        )
        .await;

        assert_eq!(
            told,
            (
                false,
                "The subagent \"Review the parser\" goes on, in its own chat, with what it did \
                 so far. Cox tells you its report once it ends its turn and your turn is not \
                 running; to wait for it sooner, call agent_report, giving that title."
                    .to_owned()
            )
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [ChatRequest::ContinueChat { subagent, .. }] = &heard[..] else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(subagent, &Subagent::Number(7));
    }

    #[tokio::test]
    async fn asks_which_subagent_to_continue_and_what_to_say() {
        let (chats, mut asked) = unbounded_channel();
        for arguments in [
            json!({ "prompt": "Go on." }),
            json!({ "title": "Review the parser" }),
            json!({ "title": "Review the parser", "prompt": " " }),
            json!({ "title": "Review the parser", "prompt": "Go on.", "run_in_background": 1 }),
        ] {
            let (error, _) = continues(arguments.clone(), &chats).await;
            assert!(error, "{arguments}");
        }
        assert!(asked.try_recv().is_err());
    }

    async fn stops(arguments: Value, chats: &UnboundedSender<ChatRequest>) -> (bool, String) {
        let params = json!({ "name": AGENT_STOP, "arguments": arguments });
        let answered = super::super::call(
            &params,
            Path::new("/work"),
            None,
            false,
            &unbounded_channel().0,
            chats,
        )
        .await
        .unwrap();
        (
            answered["isError"].as_bool().unwrap(),
            answered["content"][0]["text"].as_str().unwrap().to_owned(),
        )
    }

    #[tokio::test]
    async fn stops_a_subagent_and_answers_what_it_said_before_it_stopped() {
        let (chats, asked) = unbounded_channel();
        let window = window(
            asked,
            opened(7),
            vec![Waited {
                said: Some("Stopped.".to_owned()),
                reply: Some("Half of it.".to_owned()),
                ..Waited::default()
            }],
        );

        let told = stops(
            json!({ "title": "Review the parser", "reason": "Wrong folder." }),
            &chats,
        )
        .await;

        assert_eq!(
            told,
            (
                false,
                "The subagent \"Review the parser\" stopped. Its chat stays open, with what it \
                 did so far: to have it go on, call agent_continue, giving its title. It last \
                 said:\n\nHalf of it."
                    .to_owned()
            )
        );
        drop(chats);
        let heard = window.await.unwrap();
        let [
            ChatRequest::StopChat {
                subagent, reason, ..
            },
            ChatRequest::WaitChat { chat: 7, .. },
        ] = &heard[..]
        else {
            panic!("the window was asked {} times", heard.len());
        };
        assert_eq!(subagent, &Subagent::Title("Review the parser".to_owned()));
        assert_eq!(reason.as_deref(), Some("Wrong folder."));
    }

    #[tokio::test]
    async fn a_subagent_not_at_work_is_left_as_it_is() {
        let (chats, asked) = unbounded_channel();
        let window = window(asked, opened(7), Vec::new());

        let told = stops(json!({ "chat": 7, "reason": "idle" }), &chats).await;

        assert_eq!(
            told,
            (
                false,
                "The subagent \"Review the parser\" is not at work, so nothing was stopped. \
                 Read what it last said with agent_report, or have it go on with \
                 agent_continue, giving its title."
                    .to_owned()
            )
        );
        drop(chats);
        let heard = window.await.unwrap();
        assert!(
            matches!(&heard[..], [ChatRequest::StopChat { .. }]),
            "it waits for nothing"
        );
    }

    #[tokio::test]
    async fn asks_which_subagent_to_stop() {
        let (chats, mut asked) = unbounded_channel();
        for arguments in [
            json!({}),
            json!({ "reason": "Enough." }),
            json!({ "title": "Review the parser", "reason": 1 }),
        ] {
            let (error, _) = stops(arguments.clone(), &chats).await;
            assert!(error, "{arguments}");
        }
        assert!(asked.try_recv().is_err());
    }

    #[test]
    fn the_tools_for_subagents_say_claude_codes_own_do_not_reach_them() {
        for tool in [agent_tool(), agent_stop_tool()] {
            let description = tool["description"].as_str().unwrap();
            assert!(
                description.contains(
                    "TaskStop, SendMessage and ListAgents do not reach them, so never use \
                         those, or message other sessions, about one."
                ),
                "{description}"
            );
        }
        let agent = agent_tool();
        assert!(
            agent["description"]
                .as_str()
                .unwrap()
                .contains("To stop one, call agent_stop, giving its title."),
            "{agent}"
        );
    }

    #[tokio::test]
    async fn a_sketch_left_open_is_reported_with_the_number_that_marks_it_done() {
        let (chats, asked) = unbounded_channel();
        let stands = Waited {
            said: Some("Tried it.".to_owned()),
            sketch: Some(12),
            ..Waited::default()
        };
        let window = window(asked, opened(7), vec![stands.clone()]);

        let told = agent_report(&json!({ "title": "Review the parser" }), None, &chats)
            .await
            .unwrap();

        let marks = "Cox leaves the chat of \"Review the parser\" open, as it is a sketch, which \
                     the human ends. Once the human has seen what it made, as with \
                     show_changes, what it goes on to is agreed, and you have what you need of \
                     it, mark it done with resolve_chat, giving 12, the number the project \
                     keeps its chat by: Cox then discards the sketch, keeping what it changed \
                     apart from the project's branches, and what was said in it as a source, \
                     and takes its folder away.";
        assert_eq!(
            told,
            format!(
                "The subagent \"Review the parser\" ended its turn. It last said:\n\nTried \
                 it.\n\n{marks}"
            )
        );
        assert_eq!(
            reported("Review the parser", &stands, Vec::new()),
            format!("The subagent \"Review the parser\" reports:\n\nTried it.\n\n{marks}")
        );
        drop(chats);
        window.await.unwrap();
    }

    #[tokio::test]
    async fn reports_how_a_subagent_stands_once_it_waits() {
        let (chats, asked) = unbounded_channel();
        let window = window(
            asked,
            opened(7),
            vec![
                Waited {
                    said: Some("Built, and the tests pass.".to_owned()),
                    unoffered: Some("The agent offers no effort `max`.".to_owned()),
                    ..Waited::default()
                },
                Waited {
                    asking: Some("Edit src/main.rs".to_owned()),
                    ..Waited::default()
                },
                Waited {
                    said: Some("The benchmark runs.".to_owned()),
                    background: vec![crate::daemon::wire::Background {
                        kind: crate::daemon::wire::BackgroundKind::Command,
                        name: "cargo bench".to_owned(),
                        description: None,
                    }],
                    ..Waited::default()
                },
            ],
        );
        let report = |arguments: Value| {
            let params = json!({ "name": AGENT_REPORT, "arguments": arguments });
            let chats = chats.clone();
            async move {
                let answered = super::super::call(
                    &params,
                    Path::new("/work"),
                    None,
                    false,
                    &unbounded_channel().0,
                    &chats,
                )
                .await
                .unwrap();
                (
                    answered["isError"].as_bool().unwrap(),
                    answered["content"][0]["text"].as_str().unwrap().to_owned(),
                )
            }
        };

        assert_eq!(
            report(json!({ "title": "Review the parser" })).await,
            (
                false,
                "The subagent \"Review the parser\" ended its turn. It last said:\n\nBuilt, and \
                 the tests pass.\n\nThe agent offers no effort `max`."
                    .to_owned()
            )
        );
        assert_eq!(
            report(json!({ "chat": 7 })).await,
            (
                false,
                "The subagent \"Review the parser\" waits for the human to answer: Edit \
                 src/main.rs. It said nothing."
                    .to_owned()
            ),
            "the number still names it"
        );
        assert_eq!(
            report(json!({ "title": "Review the parser" })).await,
            (
                false,
                "The subagent \"Review the parser\" ended its turn, but still works in the \
                 background: the background command \"cargo bench\". Cox tells you once that ends \
                 and your turn is not running; to stop it, call agent_stop, giving its title. It \
                 last said:\n\nThe benchmark runs."
                    .to_owned()
            )
        );
        assert_eq!(
            report(json!({ "chat": 9 })).await,
            (true, "no chat 9".to_owned())
        );
        drop(chats);
        let heard = window.await.unwrap();
        let waited: Vec<i64> = heard
            .iter()
            .filter_map(|request| match request {
                ChatRequest::WaitChat { chat, .. } => Some(*chat),
                _ => None,
            })
            .collect();
        assert_eq!(
            waited,
            [7, 7, 7, 9],
            "the title is waited for by its number"
        );
    }

    #[tokio::test]
    async fn a_report_of_a_subagent_on_a_machine_cox_cannot_reach_says_so() {
        let (chats, asked) = unbounded_channel();
        let opened = OpenedChat {
            number: 7,
            name: "Fix the cart".to_owned(),
            folder: None,
            withheld: crate::agent::setup::Withheld::default(),
            agent: None,
        };
        let stands = Waited {
            unreachable: Some(
                "runs on `sub`, which Cox cannot reach since 12:03 (it cannot be reached: \
                 ssh: connect to host sub port 22: Operation timed out); it was at work as \
                 last heard of"
                    .to_owned(),
            ),
            ..Waited::default()
        };
        let window = window(asked, opened, vec![stands]);
        let told = agent_report(&json!({ "title": "Fix the cart" }), None, &chats)
            .await
            .unwrap();
        assert_eq!(
            told,
            "The subagent \"Fix the cart\" runs on `sub`, which Cox cannot reach since 12:03 \
             (it cannot be reached: ssh: connect to host sub port 22: Operation timed out); it \
             was at work as last heard of. Cox tells you its report once it hears from it and \
             your turn is not running: go on, or end your turn, rather than wait for it."
        );
        drop(chats);
        window.await.unwrap();
    }
}
