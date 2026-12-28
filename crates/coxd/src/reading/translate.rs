//! Text read in the human's language: the agents write the wiki in
//! English, so that every page is found by the same words, and the human
//! reads it, and whatever else they select in the window, in the language
//! `settings.json` names, as `{"translation": {"language": "Japanese"}}`
//! (see [`crate::settings::Translation`]).
//!
//! What translates is the human's to choose: an inference engine they
//! run models with, as `"engine": "llama.cpp"` (see [`engines`]), a
//! server that speaks `OpenAI`'s chat completions API, which runs
//! already, or which Cox starts when there is something to translate and
//! stops once there has been nothing for a while, so that its model is
//! loaded once for a page and not for each block (see [`server`]), asked
//! as its model takes it (see [`dialect`]); or else an agent, over ACP, which
//! the human names among the agents Cox knows, as `"agent": "Codex"`, or
//! the one a new chat talks to: no chat, as the agent of a trigger is not,
//! given no tools, and its permission requests refused.
//!
//! Text goes into the human's language when it is in English, and into
//! English when it is not (see [`Way::of`]). A page of the wiki goes into
//! the human's language a block at a time, its paragraphs, headings,
//! lists, quotes and tables, in the order of the page, while its code,
//! the HTML it holds, and its rules stay as they are, so that a model
//! made to translate, and not to keep Markdown, has only prose to
//! translate (see [`page`]); what the human selects goes whole, ahead of
//! the pages' blocks, its translation told as far as it has arrived, as
//! the server or the agent writes it (see [`text`]). Each translation is
//! kept, by what it says, its way and what translated it, in
//! `cache/translations` where Cox keeps what lasts, so
//! that a page that changed is translated again only where it changed,
//! and the wiki's own folder holds only what the agents and the human
//! wrote.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use cox_acp::{PermissionAnswer, StopReason};
use pulldown_cmark::{Event, Parser, Tag};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::agent::setup::{Policy, Setup, StageUse};
use crate::agent::{Agent, AgentEvent, Command, Start};
use crate::kept::wiki::told::options;
use crate::programs::agents::Agents;
use crate::settings::{By, Server, Translation};

pub mod dialect;
pub mod engines;
mod server;

use self::dialect::Dialect;
use self::engines::Engine;

/// The language the agents write in, and that text not in it goes into.
pub const ENGLISH: &str = "English";

/// How long a translation may take before it is given up, its server
/// left or its agent closed, for the next to go on.
const GIVES_UP_AFTER: Duration = Duration::from_mins(5);

/// The translator, once Cox has started it.
static TRANSLATOR: OnceLock<Translator> = OnceLock::new();

/// Which way text is translated: from one language into another, by the
/// names the human gives them, as the server and the agent are told.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Way {
    pub from: String,
    pub to: String,
}

impl Way {
    /// The way the human reads `text`, they reading `language`: into it,
    /// when `text` is in English, as most of its letters are of the Latin
    /// alphabet; or else into English, from `language`.
    #[must_use]
    pub fn of(text: &str, language: &str) -> Self {
        let (latin, other) = text.chars().filter(|c| c.is_alphabetic()).fold(
            (0usize, 0usize),
            |(latin, other), c| {
                if c.is_ascii() {
                    (latin + 1, other)
                } else {
                    (latin, other + 1)
                }
            },
        );
        if latin >= other {
            Self::into(language)
        } else {
            Self {
                from: language.to_owned(),
                to: ENGLISH.to_owned(),
            }
        }
    }

    /// From English into `language`, as the wiki is read.
    #[must_use]
    pub fn into(language: &str) -> Self {
        Self {
            from: ENGLISH.to_owned(),
            to: language.to_owned(),
        }
    }
}

/// A page as the human reads it in their language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    /// The language, as the human names it.
    pub language: String,
    /// The page's text, each block translated in place once it is.
    pub markdown: String,
    /// How many of its blocks are translated.
    pub done: usize,
    /// How many of its blocks are to be translated.
    pub of: usize,
    /// Why translating failed last, if it did, as the translator said.
    pub error: Option<String>,
}

/// What arrives of a translation of text the human selected: as much of
/// it as the translator has written, as it writes it, and then what it
/// comes to, the translation or why there is none.
pub type Answer = mpsc::UnboundedReceiver<Arriving>;

/// What arrives of a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arriving {
    /// The translation as far as it has been written.
    SoFar(String),
    /// The translation whole, or why there is none: the last to arrive.
    Done(Result<String, String>),
}

/// Starts the translator, which works on a thread of its own, its agent,
/// when it needs one, being one of `agents`.
pub fn start(agents: Agents) {
    let Some(folder) = crate::host::storage::path(crate::host::storage::Kept::Translations) else {
        tracing::error!("nothing is translated: there is no place to keep translations");
        return;
    };
    let _ = TRANSLATOR.set(Translator::start(folder, Some(agents), GIVES_UP_AFTER));
}

/// The page whose text is `body`, as the human reads it in the language
/// `settings.json` names, as far as it is translated, the rest of it
/// being translated from now on; or `None` when the human reads as it is
/// written.
#[must_use]
pub fn page(body: &str) -> Option<Translated> {
    let translation = crate::settings::translation()?;
    Some(TRANSLATOR.get()?.page(body, &translation))
}

/// Translates `text`, which the human selected, the way they read it, and
/// answers which way, and what it comes to; or `None` when the human
/// names no language to read in.
#[must_use]
pub fn text(text: &str) -> Option<(Way, Answer)> {
    let translation = crate::settings::translation()?;
    let translator = TRANSLATOR.get()?;
    let way = Way::of(text, &translation.language);
    let answer = translator.text(text.trim(), way.clone(), translation);
    Some((way, answer))
}

/// What translates, a text at a time, on a thread of its own.
struct Translator {
    /// Where the translations are kept.
    folder: PathBuf,
    shared: Arc<Shared>,
}

/// What the translator and its thread share.
struct Shared {
    state: Mutex<State>,
    /// Told when a job is added.
    added: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A text to translate: what it says, which way, how, the file its
/// translation is kept in, and who waits for it, if anyone does.
struct Job {
    text: String,
    way: Way,
    translation: Translation,
    file: PathBuf,
    answer: Option<mpsc::UnboundedSender<Arriving>>,
}

/// What the translator is at.
#[derive(Default)]
struct State {
    /// The texts to translate, in turn.
    jobs: VecDeque<Job>,
    /// The files of the pages' translations on the way.
    pending: HashSet<PathBuf>,
    /// The files of the pages' translations that failed, with how, which
    /// are not tried again until the human says another way.
    failed: HashMap<PathBuf, Translation>,
    /// Why translating a page failed last, and how it was translated then.
    error: Option<(Translation, String)>,
}

impl Translator {
    /// Starts the translator, keeping translations in `folder`, its agent,
    /// when it needs one, being one of `agents`, giving up a translation
    /// that takes longer than `gives_up_after`.
    fn start(folder: PathBuf, agents: Option<Agents>, gives_up_after: Duration) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            added: Condvar::new(),
        });
        let works = Worker {
            agents,
            agent: None,
            server: None,
            engine: None,
            cwd: folder.clone(),
            gives_up_after,
            shared: shared.clone(),
        };
        thread::Builder::new()
            .name("translate".to_owned())
            .spawn(move || works.work())
            .expect("a thread starts");
        Self { folder, shared }
    }

    /// The page whose text is `body` in the language of `translation`, as
    /// far as it is translated, the blocks that are not yet given to the
    /// translator.
    fn page(&self, body: &str, translation: &Translation) -> Translated {
        let way = Way::into(&translation.language);
        let mut state = self.shared.state();
        let mut done = 0;
        let mut of = 0;
        let mut added = false;
        let markdown = rebuilt(body, |text| {
            of += 1;
            let file = self.folder.join(key(&way, translation, text));
            if let Ok(translated) = fs::read_to_string(&file) {
                done += 1;
                return Some(translated);
            }
            let failed = state.failed.get(&file) == Some(translation);
            if !failed && state.pending.insert(file.clone()) {
                state.jobs.push_back(Job {
                    text: text.to_owned(),
                    way: way.clone(),
                    translation: translation.clone(),
                    file,
                    answer: None,
                });
                added = true;
            }
            None
        });
        let error = state
            .error
            .as_ref()
            .filter(|(how, _)| how == translation)
            .map(|(_, error)| error.clone());
        drop(state);
        if added {
            self.shared.added.notify_one();
        }
        Translated {
            language: translation.language.clone(),
            markdown,
            done,
            of,
            error,
        }
    }

    /// Translates `text` the way `way` says, as `translation` says, ahead
    /// of the pages' blocks, or answers what was kept of it.
    fn text(&self, text: &str, way: Way, translation: Translation) -> Answer {
        let (answer, answered) = mpsc::unbounded_channel();
        let file = self.folder.join(key(&way, &translation, text));
        if let Ok(translated) = fs::read_to_string(&file) {
            let _ = answer.send(Arriving::Done(Ok(translated)));
            return answered;
        }
        self.shared.state().jobs.push_front(Job {
            text: text.to_owned(),
            way,
            translation,
            file,
            answer: Some(answer),
        });
        self.shared.added.notify_one();
        answered
    }
}

/// The translator's thread: what it translates with.
struct Worker {
    agents: Option<Agents>,
    /// The agent that translates, once one has started, until it closes
    /// or the human names another, with the name it was named by.
    agent: Option<(Option<String>, Agent)>,
    /// The server that translates, once Cox has started one, until it has
    /// had nothing to translate for too long, or the human names another.
    server: Option<server::Started>,
    /// The engine that translated last, with what was found to translate
    /// as it, until it fails or the human names another.
    engine: Option<(Engine, Server)>,
    /// Where the agent works.
    cwd: PathBuf,
    /// How long a translation may take before it is given up.
    gives_up_after: Duration,
    shared: Arc<Shared>,
}

impl Worker {
    /// Translates each job in turn, keeping what it makes.
    fn work(mut self) {
        let span = tracing::info_span!("translate");
        let _entered = span.enter();
        loop {
            let job = {
                let mut state = self.shared.state();
                loop {
                    if let Some(job) = state.jobs.pop_front() {
                        break job;
                    }
                    let Some(idle_at) = self.server.as_ref().map(server::Started::idle_at) else {
                        state = self
                            .shared
                            .added
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                        continue;
                    };
                    let left = idle_at.saturating_duration_since(Instant::now());
                    let (waited, timed) = self
                        .shared
                        .added
                        .wait_timeout(state, left)
                        .unwrap_or_else(PoisonError::into_inner);
                    state = waited;
                    if timed.timed_out() && state.jobs.is_empty() {
                        server::stop(&mut self.server, "it had nothing to translate");
                    }
                }
            };
            // Only a selection, which a card shows, is told as it arrives.
            let told = job.answer.clone();
            let so_far = |so_far: &str| {
                if let Some(told) = &told {
                    let _ = told.send(Arriving::SoFar(so_far.to_owned()));
                }
            };
            let translated = match &job.translation.by {
                By::Server(by) => server::translate(
                    &mut self.server,
                    by,
                    &job.way,
                    &job.text,
                    self.gives_up_after,
                    so_far,
                ),
                By::Engine(engine) => self.resolved(engine).and_then(|server| {
                    let translated = server::translate(
                        &mut self.server,
                        &server,
                        &job.way,
                        &job.text,
                        self.gives_up_after,
                        so_far,
                    );
                    if translated.is_err() {
                        // What was found of it may be gone since.
                        self.engine = None;
                    }
                    translated
                }),
                By::Agent(named) => self.ask(named.as_deref(), &job.way, &job.text, so_far),
            }
            .and_then(|translated| {
                crate::host::storage::write_whole(&job.file, &translated)
                    .map_err(|error| format!("cannot keep the translation: {error}"))?;
                Ok(translated)
            });
            if let Err(error) = &translated {
                tracing::error!("cannot translate: {error}");
            }
            if let Some(answer) = job.answer {
                let _ = answer.send(Arriving::Done(translated));
                continue;
            }
            let mut state = self.shared.state();
            state.pending.remove(&job.file);
            match translated {
                Ok(_) => {
                    if state
                        .error
                        .as_ref()
                        .is_some_and(|(how, _)| *how == job.translation)
                    {
                        state.error = None;
                    }
                }
                Err(error) => {
                    state.failed.insert(job.file, job.translation.clone());
                    state.error = Some((job.translation, error));
                }
            }
        }
    }

    /// What translates as `engine` on this machine: what was found of it
    /// as it last translated, or else what is found of it now.
    fn resolved(&mut self, engine: &Engine) -> Result<Server, String> {
        if let Some((_, server)) = self.engine.as_ref().filter(|(was, _)| was == engine) {
            return Ok(server.clone());
        }
        let server = engines::resolve_here(engine)?;
        self.engine = Some((engine.clone(), server.clone()));
        Ok(server)
    }

    /// What the agent named `named` says `text` is, the way `way` says,
    /// starting it first if it is not running, telling `so_far` what it
    /// has said as it says it.
    fn ask(
        &mut self,
        named: Option<&str>,
        way: &Way,
        text: &str,
        so_far: impl FnMut(&str),
    ) -> Result<String, String> {
        let asked = self.asked(named, way, text, so_far);
        if asked.is_err() {
            // A turn that failed may leave the agent in a state of its own;
            // the next text starts another.
            self.agent = None;
        }
        asked
    }

    fn asked(
        &mut self,
        named: Option<&str>,
        way: &Way,
        text: &str,
        mut so_far: impl FnMut(&str),
    ) -> Result<String, String> {
        if self
            .agent
            .as_ref()
            .is_some_and(|(was, _)| was.as_deref() != named)
        {
            self.agent = None;
        }
        if self.agent.is_none() {
            let agents = self
                .agents
                .as_ref()
                .ok_or("there is no agent to translate with")?;
            let known = match named {
                Some(named) => agents
                    .all()
                    .into_iter()
                    .find(|known| known.name.eq_ignore_ascii_case(named) || known.id == named)
                    .ok_or_else(|| format!("Cox knows no agent named {named}"))?,
                None => agents.of(None),
            };
            let start = Start::New {
                instructions: None,
                setup: Some(setup()),
            };
            let agent = crate::agent::spawn_known(
                known,
                self.cwd.clone(),
                Vec::new(),
                crate::programs::mcp::Allows::none(),
                None,
                start,
            );
            self.agent = Some((named.map(str::to_owned), agent));
        }
        let until = Instant::now() + self.gives_up_after;
        let waits = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .map_err(|error| format!("cannot wait for the agent: {error}"))?;
        let (_, agent) = self.agent.as_mut().expect("started above");
        agent
            .commands
            .send(Command::Prompt(prompt(way, text).into()))
            .map_err(|_| "the agent closed".to_owned())?;
        let mut reply = String::new();
        loop {
            let event = waits.block_on(async {
                tokio::time::timeout_at(until.into(), agent.events.recv()).await
            });
            let Ok(event) = event else {
                return Err(gave_up(self.gives_up_after, "the agent did not answer"));
            };
            let Some(event) = event else {
                return Err("the agent closed".to_owned());
            };
            match event {
                AgentEvent::ReplyText(text) => {
                    reply.push_str(&text);
                    so_far(reply.trim());
                }
                AgentEvent::PermissionRequest { .. } => {
                    let _ = agent
                        .commands
                        .send(Command::Answer(PermissionAnswer::Cancel));
                }
                AgentEvent::LoginNeeded { .. } => {
                    return Err(
                        "the agent asks to log in: log in from a chat of it, then try again"
                            .to_owned(),
                    );
                }
                AgentEvent::TurnEnded(StopReason::EndTurn) => {
                    return Ok(unfenced(&reply, text));
                }
                AgentEvent::TurnEnded(reason) => {
                    return Err(format!("the agent's turn ended early: {reason:?}"));
                }
                AgentEvent::TurnFailed(error) | AgentEvent::TurnLimited(error) => {
                    return Err(format!("the agent's turn failed: {error}"));
                }
                AgentEvent::Closed(error) => {
                    return Err(error.map_or_else(
                        || "the agent closed".to_owned(),
                        |error| format!("the agent closed: {error}"),
                    ));
                }
                _ => {}
            }
        }
    }
}

/// How the agent that translates is set up: with no tools of Cox's own
/// and none for the stage, every permission request it makes refused.
fn setup() -> Setup {
    Setup {
        context: None,
        tools: Some(Vec::new()),
        stage: StageUse::Look,
        policy: Policy {
            allow: Vec::new(),
            reject: vec!["*".to_owned()],
            within: None,
        },
        folder: None,
    }
}

/// What the agent is asked, to translate `text` the way `way` says.
fn prompt(way: &Way, text: &str) -> String {
    format!("{} Use no tools.\n\n{text}", instructions(way))
}

/// How a model is told to translate a text the way `way` says, ahead of
/// the text.
fn instructions(way: &Way) -> String {
    let Way { from, to } = way;
    format!(
        "Translate this text from {from} into {to}. Answer with the translation alone: no \
         words of your own before or after it, and no code fence around it. Keep any Markdown \
         as it is: links and where they go, the names in [[name]] and [[name|text]] links, of \
         which you translate only the text after the |, inline code, code, and paths."
    )
}

/// `reply`, the translation of `text`, without the code fence a model
/// may put around it, when `text` is not code itself.
fn unfenced(reply: &str, text: &str) -> String {
    let reply = reply.trim();
    if text.trim_start().starts_with("```") || !reply.starts_with("```") || !reply.ends_with("```")
    {
        return reply.to_owned();
    }
    let inside = reply.trim_end_matches('`');
    match inside.split_once('\n') {
        Some((_, inside)) => inside.trim().to_owned(),
        None => reply.to_owned(),
    }
}

/// Why a translation that took longer than `gives_up_after` has none.
fn gave_up(gives_up_after: Duration, what: &str) -> String {
    format!("gave up after {gives_up_after:?}: {what}")
}

/// The name of the file the translation of `text` the way `way` says, by
/// what `translation` translates with, is kept in: another server, or
/// model of it, or agent translates it again.
fn key(way: &Way, translation: &Translation, text: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(way.from.trim().to_lowercase().as_bytes());
    hash.update(b"\n");
    hash.update(way.to.trim().to_lowercase().as_bytes());
    hash.update(b"\n");
    match &translation.by {
        By::Server(server) => {
            // As the settings say it, and not the port Cox found, which is
            // another each time, nor how long the server stays.
            hash.update(b"server\0");
            hash.update(server.url.as_bytes());
            for word in server.start.iter().flat_map(|start| &start.command) {
                hash.update(b"\0");
                hash.update(word.as_bytes());
            }
            hash.update(b"\0model\0");
            hash.update(server.model.as_deref().unwrap_or_default().as_bytes());
            // As a server's style was called before the dialects, so
            // that what it translated then is still found.
            hash.update(match server.dialect {
                Dialect::Chat => b"\0prompted".as_slice(),
                Dialect::Plamo => b"\0plamo",
            });
        }
        By::Engine(engine) => {
            // As the settings say it, and not what Cox starts it with,
            // nor how long it stays: a model or a dialect the settings
            // leave to Cox is none here.
            hash.update(b"engine\0");
            hash.update(engine.name.as_bytes());
            hash.update(b"\0model\0");
            hash.update(engine.model.as_deref().unwrap_or_default().as_bytes());
            hash.update(b"\0dialect\0");
            hash.update(engine.dialect.map_or("", Dialect::key).as_bytes());
        }
        By::Agent(Some(agent)) => {
            hash.update(b"agent\0");
            hash.update(agent.as_bytes());
        }
        By::Agent(None) => hash.update(b"agent"),
    }
    hash.update(b"\n");
    hash.update(text.as_bytes());
    let mut name = String::new();
    for byte in hash.finalize() {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".md");
    name
}

/// A block of a page to translate: where it is in the page, what goes
/// ahead of its translation, as a heading's `## `, and what it says.
struct Block {
    range: Range<usize>,
    prefix: String,
    text: String,
}

/// The blocks of `body` to translate, in order: its paragraphs, headings,
/// lists, quotes and tables, and not its code, the HTML it holds, or its
/// rules, which stay as they are.
fn blocks(body: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    let source = &body[range.clone()];
                    let block = match tag {
                        Tag::Heading { level, .. } => {
                            let text = if source.starts_with('#') {
                                source
                                    .trim()
                                    .trim_start_matches('#')
                                    .trim_end_matches('#')
                                    .trim()
                                    .to_owned()
                            } else {
                                // Underlined, its last line being the line.
                                let mut lines: Vec<&str> = source.trim_end().lines().collect();
                                lines.pop();
                                lines.join("\n").trim().to_owned()
                            };
                            Some(("#".repeat(level as usize) + " ", text))
                        }
                        Tag::Paragraph | Tag::List(_) | Tag::BlockQuote(_) | Tag::Table(_) => {
                            Some((String::new(), source.trim().to_owned()))
                        }
                        _ => None,
                    };
                    if let Some((prefix, text)) = block
                        && !text.is_empty()
                    {
                        blocks.push(Block {
                            range: range.clone(),
                            prefix,
                            text,
                        });
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    blocks
}

/// `body` with each block that `translated` has a translation of in its
/// place, keeping the space that follows it.
fn rebuilt(body: &str, mut translated: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for block in blocks(body) {
        let Some(translation) = translated(&block.text) else {
            continue;
        };
        let source = &body[block.range.clone()];
        let trailing = &source[source.trim_end().len()..];
        out.push_str(&body[at..block.range.start]);
        out.push_str(&block.prefix);
        out.push_str(translation.trim());
        out.push_str(trailing);
        at = block.range.end;
    }
    out.push_str(&body[at..]);
    out
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};

    use serde_json::{Value, json};

    use super::*;
    use crate::settings::Start;
    use crate::testing::TempDir;
    use crate::testing::waits;

    const PAGE: &str = "# GPUI layout\n\nHow [[taffy]] lays out `div`s.\n\n\
        Underlined\n----------\n\n- one\n- two\n\n```rust\nlet x = 1;\n```\n\n\
        <div>kept</div>\n\n---\n\n> Quoted.\n";

    #[test]
    fn a_page_is_translated_by_its_prose_and_not_its_code() {
        let texts: Vec<(String, String)> = blocks(PAGE)
            .into_iter()
            .map(|block| (block.prefix, block.text))
            .collect();
        assert_eq!(
            texts,
            [
                ("# ", "GPUI layout"),
                ("", "How [[taffy]] lays out `div`s."),
                ("## ", "Underlined"),
                ("", "- one\n- two"),
                ("", "> Quoted."),
            ]
            .map(|(prefix, text)| (prefix.to_owned(), text.to_owned()))
        );
    }

    #[test]
    fn a_block_not_yet_translated_stays_as_it_is() {
        let upper = rebuilt(PAGE, |text| {
            (!text.starts_with('-')).then(|| text.to_uppercase())
        });
        assert_eq!(
            upper,
            "# GPUI LAYOUT\n\nHOW [[TAFFY]] LAYS OUT `DIV`S.\n\n## UNDERLINED\n\n- one\n- two\n\n\
             ```rust\nlet x = 1;\n```\n\n<div>kept</div>\n\n---\n\n> QUOTED.\n"
        );
        assert_eq!(rebuilt(PAGE, |_| None), PAGE);
    }

    /// Into `language`, by `by`.
    fn translation(language: &str, by: By) -> Translation {
        Translation {
            language: language.to_owned(),
            by,
        }
    }

    /// The server at `url`, which someone else runs, asked for no model,
    /// in words.
    fn server(url: &str) -> Server {
        Server {
            url: url.to_owned(),
            start: None,
            model: None,
            dialect: Dialect::Chat,
        }
    }

    #[test]
    fn a_translation_is_kept_by_what_it_says_its_way_and_its_translator() {
        let japanese = Way::into("Japanese");
        let agent = translation("Japanese", By::Agent(None));
        let key = |way: &Way, text: &str| key(way, &agent, text);
        assert_eq!(key(&japanese, "a"), key(&Way::into("japanese"), "a"));
        assert_ne!(key(&japanese, "a"), key(&japanese, "b"));
        assert_ne!(key(&japanese, "a"), key(&Way::into("French"), "a"));
        assert_ne!(
            key(&japanese, "a"),
            key(&Way::of("\u{3042}", "Japanese"), "a")
        );
        let local = server("http://127.0.0.1:{port}");
        let start = |idle| Start {
            command: vec!["llama-server".to_owned()],
            idle: Duration::from_secs(idle),
        };
        let servers = [
            local.clone(),
            server("http://127.0.0.1:1234"),
            Server {
                model: Some("gemma".to_owned()),
                ..local.clone()
            },
            Server {
                dialect: Dialect::Plamo,
                ..local.clone()
            },
            Server {
                start: Some(start(300)),
                ..local.clone()
            },
        ];
        let mut hows = vec![
            agent.clone(),
            translation("Japanese", By::Agent(Some("Codex".to_owned()))),
        ];
        hows.extend(servers.map(|server| translation("Japanese", By::Server(server))));
        let keys: Vec<String> = hows
            .iter()
            .map(|how| super::key(&japanese, how, "a"))
            .collect();
        for (at, one) in keys.iter().enumerate() {
            assert!(!keys[at + 1..].contains(one), "{keys:?}");
        }
        // How long the server stays changes nothing of what it says.
        let stays = |idle| {
            let server = Server {
                start: Some(start(idle)),
                ..local.clone()
            };
            super::key(&japanese, &translation("Japanese", By::Server(server)), "a")
        };
        assert_eq!(stays(300), stays(60));
    }

    #[test]
    fn a_translation_kept_by_a_server_before_the_engines_is_still_found() {
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        let started = Server {
            url: "http://127.0.0.1:{port}".to_owned(),
            start: Some(Start {
                command: words(&[
                    "llama-server",
                    "-m",
                    "/home/me/models/x.gguf",
                    "--port",
                    "{port}",
                ]),
                idle: Duration::from_mins(1),
            }),
            model: Some("plamo-3-translate".to_owned()),
            dialect: Dialect::Plamo,
        };
        let japanese = Way::into("Japanese");
        let key = |server| {
            key(
                &japanese,
                &translation("Japanese", By::Server(server)),
                "Hello.",
            )
        };
        assert_eq!(
            key(started),
            "2a8e20f473adfa195109b50bb34d249ef2d08fa01bc0e8e2ca3b0525572607c7.md"
        );
        assert_eq!(
            key(server("http://127.0.0.1:1234/v1")),
            "9b32b6886de428731fd45284963117b0d6b0581580c404f39b13f7244bc5ebba.md"
        );
    }

    #[test]
    fn english_goes_into_the_humans_language_and_the_rest_into_english() {
        assert_eq!(Way::of("Hello, world.", "Japanese"), Way::into("Japanese"));
        assert_eq!(
            Way::of("`div` \u{3092}\u{7e2e}\u{3081}\u{308b}", "Japanese"),
            Way {
                from: "Japanese".to_owned(),
                to: ENGLISH.to_owned(),
            }
        );
        // Code and numbers alone go the way English does.
        assert_eq!(Way::of("42", "Japanese"), Way::into("Japanese"));
    }

    #[test]
    fn a_fence_around_a_reply_goes() {
        assert_eq!(
            unfenced(
                "```markdown\n\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\n```",
                "Hello"
            ),
            "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}"
        );
        assert_eq!(
            unfenced(" \u{3053}\u{3093}\u{306b}\u{3061}\u{306f} \n", "Hello"),
            "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}"
        );
        assert_eq!(unfenced("```\nx\n```", "```\nx\n```"), "```\nx\n```");
    }

    /// The page as `translator` translates it once it has all of it, or
    /// as it is when it fails.
    fn translated(translator: &Translator, body: &str, translation: &Translation) -> Translated {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let page = translator.page(body, translation);
            if page.done == page.of || page.error.is_some() || Instant::now() > until {
                return page;
            }
            // allow-sleep: polls the page until it is done or the deadline
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// A server that answers as `OpenAI`'s API does, on a port of its own,
    /// one request at a time.
    struct Fake {
        url: String,
        /// What each request for a translation said.
        asked: Arc<Mutex<Vec<Value>>>,
    }

    impl Fake {
        /// The server, `answers` writing its answer to each request for a
        /// translation.
        fn start(answers: impl Fn(&Value, &mut TcpStream) + Send + 'static) -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let asked = Arc::new(Mutex::new(Vec::new()));
            let heard = asked.clone();
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let Some((asks, body)) = request(&stream) else {
                        continue;
                    };
                    if asks.starts_with("GET /v1/models ") {
                        answer(&mut stream, "200 OK", "{}");
                    } else if asks.starts_with("POST /v1/chat/completions ") {
                        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                        heard.lock().unwrap().push(body.clone());
                        answers(&body, &mut stream);
                    } else {
                        answer(&mut stream, "404 Not Found", "{}");
                    }
                }
            });
            Self { url, asked }
        }

        /// A server that says each text in capitals, in two parts, with
        /// what it thought first.
        fn shouting() -> Self {
            Self::start(|asked, stream| {
                let text = asked["messages"]
                    .as_array()
                    .and_then(|messages| messages.last())
                    .and_then(|message| message["content"].as_str())
                    .unwrap_or_default()
                    .to_uppercase();
                let half = text.chars().count() / 2;
                let (first, rest): (String, String) = (
                    text.chars().take(half).collect(),
                    text.chars().skip(half).collect(),
                );
                streams(stream);
                event(
                    stream,
                    &json!({"choices": [{"delta": {"reasoning_content": "Hm."}}]}),
                );
                delta(stream, &first);
                delta(stream, &rest);
                ends(stream);
            })
        }

        fn asked(&self) -> Vec<Value> {
            self.asked.lock().unwrap().clone()
        }
    }

    /// The first line and the body of the request `stream` brings.
    fn request(stream: &TcpStream) -> Option<(String, Vec<u8>)> {
        let mut lines = BufReader::new(stream);
        let mut asks = String::new();
        lines.read_line(&mut asks).ok()?;
        let mut length = 0;
        loop {
            let mut header = String::new();
            lines.read_line(&mut header).ok()?;
            let header = header.trim().to_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(value) = header.strip_prefix("content-length:") {
                length = value.trim().parse().ok()?;
            }
        }
        let mut body = vec![0; length];
        lines.read_exact(&mut body).ok()?;
        Some((asks, body))
    }

    /// Answers `status` with `body`, whole.
    fn answer(stream: &mut TcpStream, status: &str, body: &str) {
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }

    /// Starts an answer that arrives in events, until the connection
    /// closes.
    fn streams(stream: &mut TcpStream) {
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        );
    }

    fn event(stream: &mut TcpStream, event: &Value) {
        let _ = write!(stream, "data: {event}\n\n");
        let _ = stream.flush();
    }

    /// Says `text` as the next part of the translation.
    fn delta(stream: &mut TcpStream, text: &str) {
        event(stream, &json!({"choices": [{"delta": {"content": text}}]}));
    }

    fn ends(stream: &mut TcpStream) {
        let _ = stream.write_all(b"data: [DONE]\n\n");
    }

    #[test]
    fn a_server_translates_the_page_a_block_at_a_time_told_how_in_words() {
        let folder = TempDir::new();
        let fake = Fake::shouting();
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let shouting = translation(
            "Shouting",
            By::Server(Server {
                model: Some("loud".to_owned()),
                ..server(&fake.url)
            }),
        );
        let page = translated(&translator, "# Hello\n\nA [[link]].\n", &shouting);
        assert_eq!(
            page,
            Translated {
                language: "Shouting".to_owned(),
                markdown: "# HELLO\n\nA [[LINK]].\n".to_owned(),
                done: 2,
                of: 2,
                error: None,
            }
        );
        let asked = fake.asked();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert_eq!(
            asked[0],
            json!({
                "messages": [
                    {"role": "system", "content": instructions(&Way::into("Shouting"))},
                    {"role": "user", "content": "Hello"},
                ],
                "stream": true,
                "model": "loud",
            })
        );
        let told = asked[0]["messages"][0]["content"].as_str().unwrap();
        assert!(told.starts_with("Translate this text from English into Shouting."));
        assert_eq!(asked[1]["messages"][1]["content"], "A [[link]].");
        // Kept, it is not asked again: a block that changed is.
        let changed = translator.page("# Hello\n\nAnother.\n", &shouting);
        assert_eq!((changed.done, changed.of), (1, 2));
        let changed = translated(&translator, "# Hello\n\nAnother.\n", &shouting);
        assert_eq!((changed.done, changed.of), (2, 2));
        assert_eq!(fake.asked().len(), 3);
    }

    #[test]
    fn a_plamo_model_is_given_the_text_alone_and_the_language_by_its_code() {
        let folder = TempDir::new();
        let fake = Fake::shouting();
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let plamo = translation(
            "Japanese",
            By::Server(Server {
                dialect: Dialect::Plamo,
                ..server(&format!("{}/v1/", fake.url))
            }),
        );
        let answer = translator.text("Shrink.", Way::into("Japanese"), plamo);
        assert_eq!(done(answer), Ok("SHRINK.".to_owned()));
        assert_eq!(
            fake.asked(),
            [json!({
                "messages": [{"role": "user", "content": "Shrink."}],
                "chat_template_kwargs": {"target_lang": "ja"},
                "temperature": 0,
                "stop": ["<|plamo:tag|>", "<|plamo:bos|>"],
                "stream": true,
            })]
        );
    }

    #[test]
    fn a_server_that_refuses_says_why_until_another_is_named() {
        let folder = TempDir::new();
        let refusing = Fake::start(|_, stream| {
            let body = r#"{"error": {"message": "no such model", "type": "not_found"}}"#;
            answer(stream, "404 Not Found", body);
        });
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let failing = translation("Japanese", By::Server(server(&refusing.url)));
        let page = translated(&translator, "Hello.\n", &failing);
        assert_eq!(page.markdown, "Hello.\n");
        assert_eq!(page.done, 0);
        assert_eq!(
            page.error.as_deref(),
            Some("the server answered 404 Not Found: no such model")
        );
        let _ = translator.page("Hello.\n", &failing);
        let working = Fake::shouting();
        let working = translation("Japanese", By::Server(server(&working.url)));
        let page = translated(&translator, "Hello.\n", &working);
        assert_eq!((page.done, page.error), (1, None));
        assert_eq!(
            refusing.asked().len(),
            1,
            "the refusing server is not asked again, though asked before the working one"
        );
    }

    #[test]
    fn a_server_that_writes_nothing_or_fails_as_it_writes_translates_nothing() {
        let folder = TempDir::new();
        let silent = Fake::start(|asked, stream| {
            streams(stream);
            if asked["messages"][1]["content"] == "Fail." {
                delta(stream, "\u{5931}");
                event(stream, &json!({"error": {"message": "out of memory"}}));
            }
            ends(stream);
        });
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Server(server(&silent.url)));
        let way = Way::into("Japanese");
        let answer = translator.text("Shrink.", way.clone(), by.clone());
        assert_eq!(done(answer), Err("the server wrote nothing".to_owned()));
        let answer = translator.text("Fail.", way, by);
        assert_eq!(
            done(answer),
            Err("the server failed: out of memory".to_owned())
        );
    }

    #[test]
    fn a_selection_is_translated_whole_and_kept() {
        let folder = TempDir::new();
        let fake = Fake::shouting();
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Server(server(&fake.url)));
        let text = "\u{7e2e}\u{3081}\u{308b}\u{3002}\n\nok\u{3002}";
        let way = Way::of(text, &by.language);
        let answer = translator.text(text, way.clone(), by.clone());
        assert_eq!(
            done(answer),
            Ok("\u{7e2e}\u{3081}\u{308b}\u{3002}\n\nOK\u{3002}".to_owned())
        );
        let told = fake.asked()[0]["messages"][0]["content"].clone();
        let told = told.as_str().unwrap();
        assert!(told.starts_with("Translate this text from Japanese into English."));
        // Kept, it is answered at once.
        let mut again = translator.text(text, way, by);
        assert_eq!(
            again.try_recv(),
            Ok(Arriving::Done(Ok(
                "\u{7e2e}\u{3081}\u{308b}\u{3002}\n\nOK\u{3002}".to_owned()
            )))
        );
        assert_eq!(fake.asked().len(), 1);
    }

    /// What `answer` comes to, or `None` when it has not come to anything
    /// within `time`.
    fn done_within(answer: Answer, time: Duration) -> Option<Result<String, String>> {
        let (sender, came) = std::sync::mpsc::channel();
        thread::spawn(move || sender.send(done(answer)));
        came.recv_timeout(time).ok()
    }

    /// The address of a port of this machine nothing listens on.
    fn closed() -> String {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    }

    /// A server Cox starts with `script`, which `sh` runs, to answer at
    /// `url`, and stops after `idle` with nothing to translate.
    fn started(url: &str, script: String, idle: Duration) -> Translation {
        let start = Start {
            command: vec!["sh".to_owned(), "-c".to_owned(), script],
            idle,
        };
        let server = Server {
            start: Some(start),
            ..server(url)
        };
        translation("Shouting", By::Server(server))
    }

    /// The processes `pids` lists, one a line, once it lists `many`: a
    /// program is asked as soon as it started, which may be before it
    /// wrote its line.
    fn listed(pids: &std::path::Path, many: usize) -> Vec<libc::pid_t> {
        let mut listed = Vec::new();
        waits::until("the programs that started are listed", || {
            let pids = fs::read_to_string(pids).unwrap_or_default();
            listed = pids.lines().filter_map(|pid| pid.parse().ok()).collect();
            listed.len() >= many
        });
        listed
    }

    /// Whether the process `pid` is there.
    fn runs(pid: libc::pid_t) -> bool {
        // SAFETY: signal 0 only asks whether the process is there.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[test]
    fn a_server_cox_starts_stays_for_the_texts_that_follow_and_goes_once_idle() {
        let folder = TempDir::new();
        let fake = Fake::shouting();
        let pids = folder.join("pids");
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = started(
            &fake.url,
            format!("echo $$ >> '{}'; exec sleep 600", pids.display()),
            Duration::from_millis(200),
        );
        let page = translated(&translator, "# Hello\n\nA [[link]].\n\nMore.\n", &by);
        assert_eq!((page.done, page.of, page.error), (3, 3, None));
        let first = listed(&pids, 1);
        assert_eq!(first.len(), 1, "it starts once for the page's blocks");
        waits::until("the idle server is stopped", || !runs(first[0]));

        let answer = translator.text("Grow.", Way::into("Shouting"), by);
        assert_eq!(done(answer), Ok("GROW.".to_owned()));
        let both = listed(&pids, 2);
        assert_eq!(both.len(), 2, "it starts again for the next text");
        waits::until("the idle server is stopped again", || !runs(both[1]));
    }

    #[test]
    fn an_engine_of_the_humans_is_started_with_the_model_found_and_asked_as_its_name_tells() {
        let folder = TempDir::new();
        let fake = Fake::shouting();
        let started = folder.join("started");
        let model = folder.join("models/plamo-3-translate-8b-Q4_K_M.gguf");
        fs::create_dir_all(model.parent().unwrap()).unwrap();
        fs::write(&model, b"gguf").unwrap();
        let entry = json!({
            "start": ["sh", "-c", format!("echo \"$0\" >> '{}'; exec sleep 600", started.display()),
                "{model}"],
            "url": fake.url,
            "models": folder.join("models"),
            "idle": 1,
        });
        let engine = Engine::of("mine", Some(&entry), None).unwrap();
        let translator = Translator::start(folder.join("kept"), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Engine(engine.clone()));
        let page = translated(&translator, "# Hello\n\nMore.\n", &by);
        assert_eq!((page.done, page.of, page.error), (2, 2, None));
        assert_eq!(page.markdown, "# HELLO\n\nMORE.\n");
        // Started once for the page, with the model found in its folder.
        waits::until("the engine says what it was started with", || {
            started.is_file()
        });
        let with = fs::read_to_string(&started).unwrap();
        assert_eq!(with.lines().collect::<Vec<_>>(), [model.to_str().unwrap()]);
        assert_eq!(
            fake.asked()[0],
            json!({
                "messages": [{"role": "user", "content": "Hello"}],
                "chat_template_kwargs": {"target_lang": "ja"},
                "temperature": 0,
                "stop": ["<|plamo:tag|>", "<|plamo:bos|>"],
                "stream": true,
                "model": model.to_str().unwrap(),
            })
        );

        // What it translated is kept by its name, its model and its
        // dialect as the settings say them, and not by how it starts.
        let japanese = Way::into("Japanese");
        let key = |engine: &Engine| {
            let by = translation("Japanese", By::Engine(engine.clone()));
            super::key(&japanese, &by, "Hello")
        };
        let other = |entry: Value| Engine::of("mine", Some(&entry), None).unwrap();
        let restarted = other(json!({"start": ["serve", "--fast"], "idle": 300}));
        assert_eq!(key(&engine), key(&restarted));
        let renamed = Engine {
            name: "other".to_owned(),
            ..engine.clone()
        };
        let chosen = other(json!({"start": ["serve"], "model": "/m/qwen.gguf"}));
        let said = other(json!({"start": ["serve"], "dialect": "chat"}));
        let keys = [key(&engine), key(&renamed), key(&chosen), key(&said)];
        for (at, one) in keys.iter().enumerate() {
            assert!(!keys[at + 1..].contains(one), "{keys:?}");
        }
    }

    #[test]
    fn an_engine_with_nothing_to_translate_with_says_so() {
        let folder = TempDir::new();
        let entry = json!({"start": ["serve", "{model}"], "models": folder.join("none")});
        let engine = Engine::of("mine", Some(&entry), None).unwrap();
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Engine(engine));
        let answer = translator.text("Shrink.", Way::into("Japanese"), by);
        assert_eq!(
            done(answer),
            Err("mine has no model to translate with".to_owned())
        );
    }

    /// Translates a sentence with the llama.cpp of this machine, as the
    /// settings screen's choice of it does with nothing else chosen:
    /// `cargo test -p coxd --lib the_llama_cpp_of_this_machine -- --ignored
    /// --nocapture`. It needs `llama-server` and a `PLaMo` Translate
    /// model in `~/models`, and says what it found and started.
    #[test]
    #[ignore = "needs llama-server and a PLaMo Translate model on this machine"]
    fn the_llama_cpp_of_this_machine_translates_a_sentence_into_japanese() {
        let folder = TempDir::new();
        let engine = Engine::of("llama.cpp", None, None).unwrap();
        let found = engines::look(&engine, &crate::programs::tools::Around::here());
        for binary in &found.binaries {
            println!("binary: {}", binary.path.display());
        }
        for model in &found.models {
            println!("model: {} ({})", model.id, model.from);
        }
        let server = engines::resolve(&engine, &found).expect("llama.cpp translates here");
        let start = server.start.as_ref().expect("Cox starts llama.cpp");
        println!("starts: {}", start.command.join(" "));
        assert_eq!(server.dialect, Dialect::Plamo);
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Engine(engine));
        let text = "The server stops after five minutes without text to translate.";
        let answer = translator.text(text, Way::into("Japanese"), by);
        let translated = done(answer).expect("the sentence is translated");
        println!("translated: {translated}");
        assert!(!translated.is_ascii(), "{translated}");
    }

    #[test]
    fn a_server_that_ends_as_it_starts_says_what_it_wrote_last() {
        let folder = TempDir::new();
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = started(
            &closed(),
            "echo loading >&2; echo no model >&2; exit 3".to_owned(),
            Duration::from_mins(5),
        );
        let answer = translator.text("Shrink.", Way::into("Shouting"), by);
        assert_eq!(
            done(answer),
            Err("sh ended (exit status: 3): no model".to_owned())
        );
    }

    #[test]
    fn a_server_that_does_not_get_ready_is_given_up_and_stopped_and_the_next_translates() {
        let folder = TempDir::new();
        let pids = folder.join("pids");
        let translator = Translator::start(folder.to_path_buf(), None, Duration::from_secs(1));
        let stuck = started(
            &closed(),
            format!("echo $$ >> '{}'; exec sleep 600", pids.display()),
            Duration::from_mins(5),
        );
        let way = Way::into("Shouting");
        let answer = translator.text("Shrink.", way.clone(), stuck.clone());
        let error = done_within(answer, Duration::from_secs(10))
            .expect("the translation is given up")
            .unwrap_err();
        assert!(error.starts_with("gave up"), "{error}");
        let stuck_pid = listed(&pids, 1)[0];
        waits::until("the server that never got ready is stopped", || {
            !runs(stuck_pid)
        });
        let mut not_kept = translator.text("Shrink.", way.clone(), stuck);
        assert!(not_kept.try_recv().is_err());
        let fake = Fake::shouting();
        let quick = translation("Shouting", By::Server(server(&fake.url)));
        let answer = translator.text("Grow.", way, quick);
        assert_eq!(
            done_within(answer, Duration::from_secs(20)),
            Some(Ok("GROW.".to_owned()))
        );
    }

    #[test]
    fn a_server_that_stops_answering_is_given_up() {
        let folder = TempDir::new();
        let (go_on, waits_for) = std::sync::mpsc::channel::<()>();
        let stalled = Fake::start(move |_, stream| {
            streams(stream);
            delta(stream, "\u{7e2e}");
            let _ = waits_for.recv();
        });
        let translator = Translator::start(folder.to_path_buf(), None, Duration::from_secs(1));
        let by = translation("Japanese", By::Server(server(&stalled.url)));
        let answer = translator.text("Shrink.", Way::into("Japanese"), by);
        let error = done_within(answer, Duration::from_secs(10))
            .expect("the translation is given up")
            .unwrap_err();
        assert!(error.starts_with("gave up"), "{error}");
        drop(go_on);
    }

    #[test]
    fn an_agent_that_does_not_answer_is_given_up() {
        let folder = TempDir::new();
        let silent = Agents::new(
            vec![
                "sh".to_owned(),
                "-c".to_owned(),
                "cat >/dev/null".to_owned(),
            ],
            Vec::new(),
            Vec::new(),
        );
        let translator =
            Translator::start(folder.to_path_buf(), Some(silent), Duration::from_secs(1));
        let asked = translation("Japanese", By::Agent(None));
        let answer = translator.text("Shrink.", Way::into("Japanese"), asked);
        let error = done_within(answer, Duration::from_secs(10))
            .expect("the translation is given up")
            .unwrap_err();
        assert!(error.starts_with("gave up"), "{error}");
    }

    /// What `answer` comes to once it is done.
    fn done(mut answer: Answer) -> Result<String, String> {
        loop {
            match answer.blocking_recv() {
                Some(Arriving::Done(translated)) => return translated,
                Some(Arriving::SoFar(_)) => {}
                None => panic!("the translator stopped"),
            }
        }
    }

    #[test]
    fn a_selection_is_told_as_far_as_it_has_arrived() {
        let folder = TempDir::new();
        let (go_on, waits_for) = std::sync::mpsc::channel::<()>();
        let slow = Fake::start(move |_, stream| {
            streams(stream);
            delta(stream, "\u{7e2e}");
            let _ = waits_for.recv();
            delta(stream, "\u{3081}\u{308b}");
            ends(stream);
        });
        let translator = Translator::start(folder.to_path_buf(), None, GIVES_UP_AFTER);
        let by = translation("Japanese", By::Server(server(&slow.url)));
        let mut answer = translator.text("Shrink.", Way::into("Japanese"), by);
        assert_eq!(
            answer.blocking_recv(),
            Some(Arriving::SoFar("\u{7e2e}".to_owned()))
        );
        go_on.send(()).unwrap();
        assert_eq!(
            answer.blocking_recv(),
            Some(Arriving::SoFar("\u{7e2e}\u{3081}\u{308b}".to_owned()))
        );
        assert_eq!(
            answer.blocking_recv(),
            Some(Arriving::Done(Ok("\u{7e2e}\u{3081}\u{308b}".to_owned())))
        );
    }
}
