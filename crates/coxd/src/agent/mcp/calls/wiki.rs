//! The tools that search, read and write the wikis: the project's own and
//! the human's.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::raw::{Shelf, raws};
use super::whereabouts;
use crate::agent::mcp::{ChatRequest, Whereabouts};
use crate::kept::{raw, wiki};

pub(super) const WIKI_SEARCH: &str = "wiki_search";
pub(super) const WIKI_READ: &str = "wiki_read";
pub(super) const WIKI_WRITE: &str = "wiki_write";

/// What `wiki_read` calls the project's own wiki.
const PROJECT: &str = "project";

/// What `wiki_read` calls the human's wiki.
const HUMAN: &str = "human";

/// The tools that read and write the human's wiki, as the agent learns
/// of them.
pub(super) fn wiki_tools() -> [Value; 3] {
    [
        json!({
            "name": WIKI_SEARCH,
            "description": "Searches the wikis: Markdown pages by topic, of what the \
                agents learned, such as why a choice was made, what a library needs, or \
                what failed and why: this project's own wiki, of what holds only of it, \
                and the human's, of what the agents of all their projects learned. \
                Answers the pages that have every word of the query, whatever the case, \
                wiki by wiki, those that have them most first, each by its name and title \
                with the first lines that have them. Read a page with wiki_read.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "The words to look for, as `gpui scroll`.",
                    },
                },
                "required": ["query"],
            },
        }),
        json!({
            "name": WIKI_READ,
            "description": "Reads a page of the wikis, whole, with its links to other \
                pages as [[name]] and, under \"Used in\", where it was used: the day, the \
                project, the chat, the commit and the code; this project's page of that \
                name, if it has one, or else the human's. Without a page, reads the \
                indexes, which list the pages.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "page": {
                        "type": "string",
                        "description": "The page's name, as wiki_search gives it, as \
                            `gpui-layout` or `rust/errors`; the index unless given.",
                    },
                    "wiki": {
                        "type": "string",
                        "enum": [PROJECT, HUMAN],
                        "description": "The wiki to read it from: `project`, this \
                            project's own, or `human`, the human's; the project's if it \
                            has the page, unless given.",
                    },
                },
            },
        }),
        json!({
            "name": WIKI_WRITE,
            "description": "Writes a page of the human's wiki, whole, in place of what it \
                said: read it first with wiki_read when it is there, and keep what still \
                holds. A page is of one topic, starting with its `# ` title and a line on \
                what it is about, and links to others as [[name]]. Write it in English, \
                whatever language the chat speaks, so that every chat finds it by the same \
                words; the human reads it in their own language, as Cox translates it. A page is \
                what was made of what the agents read and the chats said, which stay as they \
                were: give the sources it was made from, those kept with raw_keep, and \
                the chats, this one too, for what the human said there. Cox adds, under \"Used in\", where this chat used it: the day, the \
                project, the chat, the commit its folder is at, the sources and the paths you \
                give. What holds only of this \
                project, as of its own people, customers or plans, keep in its own wiki \
                with keep_in_project, so that only its chats find the page. Answers the \
                page's file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "page": {
                        "type": "string",
                        "description": "The page's name: words and `/`, as `gpui-layout` \
                            or `rust/errors`.",
                    },
                    "text": {
                        "type": "string",
                        "description": "The whole page, as Markdown, from its `# ` title.",
                    },
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "The paths of the code the page is of, from the \
                            working directory, as `src/view.rs`.",
                    },
                    "sources": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "What the page was made from, one at least: the \
                            sources kept, by their names as raw_keep and raw_read give them, \
                            as `research/2026-11-10-mock`, and the chats, as `chat 3`.",
                    },
                    "keep_in_project": {
                        "type": "boolean",
                        "description": "true writes the page in this project's own wiki, \
                            for its chats alone; false in the human's, for every project; \
                            unless given, in the project's if it has the page, or else the \
                            human's.",
                    },
                },
                "required": ["page", "text", "sources"],
            },
        }),
    ]
}

/// The wikis a chat in the project of `folder`, if it is in one, reads,
/// the first first: the project's own, then the human's.
fn wikis(folder: Option<&Path>) -> Vec<Shelf> {
    let mut wikis = Vec::new();
    if let Some(folder) = folder {
        wikis.push(Shelf {
            called: "this project's wiki",
            root: folder.join(wiki::PROJECT_WIKI),
            own: true,
        });
    }
    wikis.push(Shelf {
        called: "the human's wiki",
        root: crate::settings::wiki(),
        own: false,
    });
    wikis
}

/// Searches the wikis for what `arguments` ask, and tells what it found.
pub(super) async fn wiki_search(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .filter(|query| !query.trim().is_empty())
        .ok_or("no query: give the words to look for as `query`")?;
    let Whereabouts { folder, .. } = whereabouts(chats).await?;
    let mut told = format!("The pages that have every word of `{query}`:");
    let mut any = false;
    for wiki in wikis(folder.as_deref()) {
        let found = wiki::search(&wiki.root, query);
        if found.is_empty() {
            continue;
        }
        any = true;
        let _ = write!(told, "\n\nIn {}:", wiki.called);
        for page in found {
            let _ = write!(told, "\n\n{}: {}", page.name, page.title);
            for line in page.lines {
                let _ = write!(told, "\n  {line}");
            }
        }
    }
    if any {
        Ok(told)
    } else {
        Ok(format!("No page of the wikis has every word of `{query}`."))
    }
}

/// Reads the page of the wikis `arguments` name, or their indexes.
pub(super) async fn wiki_read(
    arguments: &Value,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let page = match arguments.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) => Some(page.as_str()),
        Some(_) => return Err("`page` is not a string".to_owned()),
    };
    let given = match arguments.get("wiki") {
        None | Some(Value::Null) => None,
        Some(Value::String(wiki)) if wiki == PROJECT => Some(true),
        Some(Value::String(wiki)) if wiki == HUMAN => Some(false),
        Some(_) => return Err(format!("`wiki` is neither `{PROJECT}` nor `{HUMAN}`")),
    };
    let Whereabouts { folder, .. } = whereabouts(chats).await?;
    if given == Some(true) && folder.is_none() {
        return Err("this chat is Cox's own, of no project, so it has no project wiki".to_owned());
    }
    let wikis: Vec<Shelf> = wikis(folder.as_deref())
        .into_iter()
        .filter(|wiki| given.is_none_or(|own| wiki.own == own))
        .collect();
    let Some(page) = page.filter(|page| page.trim().trim_end_matches(".md") != wiki::INDEX) else {
        let indexes: Vec<String> = wikis
            .iter()
            .map(|wiki| format!("{}:\n\n{}", wiki.called, index(&wiki.root)))
            .collect();
        return Ok(indexes.join("\n\n"));
    };
    let mut missing = None;
    for wiki in &wikis {
        match wiki::read(&wiki.root, page) {
            Ok(text) => return Ok(text),
            Err(error) => missing = Some(error),
        }
    }
    Err(format!(
        "{}: find its name with wiki_search",
        missing.unwrap_or_default()
    ))
}

/// The index of the wiki at `root`, or its pages when it has none.
fn index(root: &Path) -> String {
    if let Ok(index) = wiki::read(root, wiki::INDEX) {
        return index;
    }
    let pages = wiki::pages(root);
    if pages.is_empty() {
        "It has no pages yet.".to_owned()
    } else {
        format!("It has no index; its pages: {}", pages.join(", "))
    }
}

/// Writes the page of the wikis `arguments` give, noting where the chat,
/// in `cwd`, used it.
pub(super) async fn wiki_write(
    arguments: &Value,
    cwd: &Path,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let page = arguments
        .get("page")
        .and_then(Value::as_str)
        .ok_or("no page: give the page's name as `page`")?;
    let text = arguments
        .get("text")
        .and_then(Value::as_str)
        .ok_or("no text: give the whole page as `text`")?;
    let paths = strings(arguments, "paths")?;
    let keep = match arguments.get("keep_in_project") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(keep)) => Some(*keep),
        Some(_) => return Err("`keep_in_project` is not true or false".to_owned()),
    };
    let sources = strings(arguments, "sources")?;
    let Whereabouts {
        project,
        folder,
        chat,
        kept,
    } = whereabouts(chats).await?;
    sources_there(&sources, folder.as_deref())?;
    let mut wikis = wikis(folder.as_deref());
    let own = match keep {
        Some(true) if folder.is_none() => {
            return Err(
                "this chat is Cox's own, of no project, so it has no project wiki: write \
                 the page without keep_in_project"
                    .to_owned(),
            );
        }
        Some(keep) => keep,
        None => wikis.first().is_some_and(|wiki| {
            wiki.own && wiki::file(&wiki.root, page).is_ok_and(|file| file.exists())
        }),
    };
    let wiki = wikis.remove(usize::from(!own && folder.is_some()));
    let used = wiki::Used {
        day: wiki::today(),
        project,
        chat,
        kept,
        commit: wiki::commit_of(cwd),
        paths,
        sources,
    };
    let file = wiki::write(&wiki.root, page, text, &used)?;
    chats
        .send(ChatRequest::WikiWritten {
            page: page.to_owned(),
        })
        .ok();
    Ok(format!(
        "{} is written, in {}, used {}.",
        file.display(),
        wiki.called,
        used.line().trim_start_matches("- ")
    ))
}

/// The strings `arguments` give as `key`, none unless given.
fn strings(arguments: &Value, key: &str) -> Result<Vec<String>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`{key}` holds something that is not a string"))
            })
            .collect(),
        Some(_) => Err(format!("`{key}` is not an array of strings")),
    }
}

/// Whether `sources`, what a page of the wiki is made from, are there
/// for a chat in the project of `folder`, if it is in one: one at least,
/// each a source kept, of the project or the human, or a chat, as
/// `chat 3`; or why not.
fn sources_there(sources: &[String], folder: Option<&Path>) -> Result<(), String> {
    if sources.is_empty() {
        return Err(
            "no sources: give what the page was made from as `sources`, the sources kept \
             with raw_keep by their names, and the chats, as `chat 3`, this one too for what the human said here"
                .to_owned(),
        );
    }
    let shelves = raws(folder);
    for source in sources {
        let chat = source
            .strip_prefix("chat ")
            .is_some_and(|number| number.parse::<u64>().is_ok());
        let kept = || {
            shelves
                .iter()
                .any(|shelf| raw::read(&shelf.root, source).is_ok())
        };
        if !chat && !kept() {
            return Err(format!(
                "{source} is no source kept, nor a chat as `chat 3`: find the sources' names \
                 with raw_read or raw_search"
            ));
        }
    }
    Ok(())
}
