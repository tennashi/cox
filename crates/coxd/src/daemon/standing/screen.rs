//! What the human has open in Cox's window, as the standing thread sees
//! it: the thread is in no project and has no stage, and the human
//! speaks to it of "this page" or "the map I have open".
//!
//! - what it is ([`Screen`]): the project chosen, the chat shown, what
//!   is open over the window, and the tab shown on the stage in the
//!   middle, worked out from what the window told coxd of each as it
//!   changed, never kept. None while no window is there, as when the
//!   human writes from their phone;
//! - how its agent is told it ([`Before::told`]): with a line of the
//!   human's,
//!   when it differs from what a line last told (see
//!   [`super::Standing::projects`]). What the window shows changing
//!   starts no turn of it;
//! - how its agent reads it ([`Daemon::see_screen`]), with `see_screen`:
//!   what the tab shown shows, as the window tells it (see
//!   [`FromDaemon::Look`]) or as coxd reads it itself ([`read`]), or a
//!   picture of the whole window (see [`FromDaemon::LookAtWindow`]). It
//!   only reads: the window opens nothing for it, and nothing in it is
//!   clicked or typed.

use std::fmt::Write as _;
use std::path::PathBuf;

use cox_core::tabs::{KeptTab, Lines, OnBranch, Seeing, TabId};
use tokio::sync::oneshot;

use crate::agent::mcp::{Sees, Sight};
use crate::daemon::chat::spawn;
use crate::daemon::wire::{FromDaemon, Looked, Over, Unlooked, View};
use crate::daemon::{Daemon, Glance};
use crate::project::repositories::{read_on_branch, read_on_disk};

/// What the screen is told under, with a line of the human's. It is in
/// the thread's prompts, as [`super::STANCE`] is, and holds none of the
/// words the window tests' fake agent takes for cues.
pub(in crate::daemon) const SCREEN: &str = "What Cox's window on the Mac shows the human now, \
    as this line goes. It is told you so that you know what they mean when they speak of what \
    is on their screen: it alone is nothing to report, and nothing to act on. To read what the \
    tab shows, or to see the whole window, call see_screen:";

/// What its agent is told while no window is there.
pub(in crate::daemon) const NO_WINDOW: &str = "Cox's window is not open on the Mac now: the \
    human has no screen of Cox's before them there, as when they write from their phone.";

/// What the address of every page of Cox's own starts with (see
/// `cox_core::tabs`), before the name of the page.
const OF_COX: &str = "cox://";

/// The widest picture asked of the window, in pixels: the text of a page
/// reads at it, and a wider one costs the agent more to read.
const WIDEST: u32 = 1440;

/// The most of a tab's text its agent is told, in characters.
const MOST_TEXT: usize = 30_000;

/// How many lines around those a file is shown at its agent is told, of
/// a file too long to tell whole.
const AROUND: usize = 100;

/// What covers the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Covers {
    Settings,
    /// The card where the human edits the project of this name.
    Project(String),
    NewProject,
}

/// What Cox's window shows the human.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct Screen {
    /// The project chosen, by its name, or none for Cox's own chats.
    pub project: Option<String>,
    /// The chat shown, by its title and the number it is kept by.
    pub chat: Option<(String, i64)>,
    /// Whether the float of the thread is open.
    pub float: bool,
    pub over: Option<Covers>,
    /// The folder of the stage in the middle of the window.
    pub folder: PathBuf,
    /// How many tabs that stage has.
    pub tabs: usize,
    /// The tab it shows, by its name.
    pub tab: Option<(TabId, KeptTab)>,
}

impl Screen {
    /// What it is, a line each.
    fn listed(&self) -> String {
        let mut told = match &self.project {
            Some(project) => format!("- project chosen: {project}, in {}", self.folder.display()),
            None => "- no project chosen: Cox's own chats, in no project".to_owned(),
        };
        match &self.chat {
            Some((title, number)) => {
                let _ = write!(told, "\n- chat shown: \"{title}\" (chat {number})");
            }
            None => told.push_str("\n- chat shown: none"),
        }
        match &self.tab {
            Some((_, tab)) => {
                let _ = write!(
                    told,
                    "\n- tab shown on the stage, of {}: {}",
                    self.tabs,
                    tab_told(tab)
                );
            }
            None => told.push_str("\n- tab shown on the stage: none, it has no tab"),
        }
        match &self.over {
            Some(Covers::Settings) => told.push_str("\n- open over all of it: the settings"),
            Some(Covers::Project(name)) => {
                let _ = write!(
                    told,
                    "\n- open over all of it: the card of the project {name}"
                );
            }
            Some(Covers::NewProject) => {
                told.push_str("\n- open over all of it: the card that makes a project");
            }
            None => {}
        }
        if self.float {
            told.push_str("\n- the float of their conversation with you is open");
        }
        told
    }
}

/// What the human has before them of Cox's window, as a line of theirs
/// finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Before {
    Screen(Box<Screen>),
    /// No window is there.
    NoWindow,
}

impl Before {
    /// What the thread's agent is told of it, with a line.
    pub(in crate::daemon) fn told(&self) -> String {
        match self {
            Self::Screen(screen) => format!("{SCREEN}\n{}", screen.listed()),
            Self::NoWindow => NO_WINDOW.to_owned(),
        }
    }
}

/// What the tab `tab` is of, in a few words.
fn tab_told(tab: &KeptTab) -> String {
    match tab {
        KeptTab::Page { url, title } => match url.strip_prefix(OF_COX) {
            Some(rest) => {
                let name = rest.split(['/', '#', '?']).next().unwrap_or_default();
                format!("Cox's own page \"{name}\" ({url})")
            }
            None if title.trim().is_empty() => format!("the web page {url}"),
            None => format!("the web page \"{title}\" ({url})"),
        },
        KeptTab::Markdown { path } => format!("the Markdown file {}", path.display()),
        KeptTab::Terminal { title } if title.trim().is_empty() => "a terminal".to_owned(),
        KeptTab::Terminal { title } => format!("a terminal, titled \"{title}\""),
        KeptTab::File {
            path,
            lines,
            branch,
        } => {
            let mut told = format!("the file {}", path.display());
            if let Some(on) = branch {
                let _ = write!(told, ", as the branch {} has it", on.branch);
            }
            if let Some(lines) = lines {
                let _ = write!(told, ", at lines {} to {}", lines.first, lines.last);
            }
            told
        }
        KeptTab::Files { .. } => "the tree of the files, with no file chosen".to_owned(),
        KeptTab::Changes { folder, .. } => {
            format!("what changed in the files of {}", folder.display())
        }
        KeptTab::Flow { call } => format!("the flow of the tool call {call} through Cox"),
        KeptTab::Android { device } => format!("the Android device \"{device}\""),
        KeptTab::AndroidDevices => "the list of the Android devices".to_owned(),
        KeptTab::MacWindow { app, title } if title.is_empty() => {
            format!("a window of the Mac's app {app}")
        }
        KeptTab::MacWindow { app, title } => {
            format!("the window \"{title}\" of the Mac's app {app}")
        }
        KeptTab::MacWindows => "the list of the Mac's windows".to_owned(),
        KeptTab::Diagram { .. } => "a Mermaid diagram of a reply".to_owned(),
    }
}

/// Who has what a tab shows.
#[derive(Debug, PartialEq, Eq)]
enum Has {
    /// The window alone, which tells it as a picture or as text.
    Window,
    /// coxd, which reads it from the disk or from Git.
    Coxd(Read),
    /// No one has more than what the tab is of.
    NoOne,
}

/// What coxd reads of a tab itself.
#[derive(Debug, PartialEq, Eq)]
enum Read {
    File {
        path: PathBuf,
        lines: Option<Lines>,
        branch: Option<OnBranch>,
    },
    Changes {
        folder: PathBuf,
    },
    Diagram {
        source: String,
    },
}

/// Who has what `tab` shows. A page is the window's, whatever it is of:
/// the map and the Activity page too, which a phone draws itself.
fn has(tab: &KeptTab) -> Has {
    match tab.seeing() {
        Seeing::Picture | Seeing::Text | Seeing::Map { .. } | Seeing::Activity => Has::Window,
        Seeing::Markdown { path } => Has::Coxd(Read::File {
            path: path.to_owned(),
            lines: None,
            branch: None,
        }),
        Seeing::Read {
            path,
            lines,
            branch,
        } => Has::Coxd(Read::File {
            path: path.to_owned(),
            lines,
            branch: branch.cloned(),
        }),
        Seeing::Diff { folder } => Has::Coxd(Read::Changes {
            folder: folder.to_owned(),
        }),
        Seeing::Diagram { source } => Has::Coxd(Read::Diagram {
            source: source.to_owned(),
        }),
        Seeing::Files { .. } | Seeing::Flow { .. } => Has::NoOne,
    }
}

/// What the tab says, as coxd reads `read`; slow, as it reads the disk
/// or runs Git.
fn read(read: &Read) -> String {
    match read {
        Read::File {
            path,
            lines,
            branch,
        } => {
            let text = match branch {
                Some(on) => read_on_branch(path, on),
                None => read_on_disk(path),
            };
            match text {
                Ok(text) => numbered(&text, *lines),
                Err(why) => format!("The file cannot be read: {why}."),
            }
        }
        Read::Changes { folder } => match cox_git::changes::read(folder) {
            Ok(diff) => changes(&diff),
            Err(why) => format!("What changed cannot be read: {why}."),
        },
        Read::Diagram { source } => format!("Its source:\n{}", cut(source)),
    }
}

/// The lines of `text`, each after its number, as its agent is told
/// them: all of them, or, of a file too long for [`MOST_TEXT`], those
/// from the top, or from [`AROUND`] lines before `lines`, which the
/// tab shows it at.
fn numbered(text: &str, lines: Option<Lines>) -> String {
    let all: Vec<&str> = text.lines().collect();
    let whole = text.len() + all.len() * 8 <= MOST_TEXT;
    let first = match lines {
        Some(lines) if !whole => lines.first.saturating_sub(1 + AROUND).min(all.len()),
        _ => 0,
    };
    let mut told = String::new();
    let mut last = first;
    for (index, line) in all.iter().enumerate().skip(first) {
        if told.len() + line.len() > MOST_TEXT {
            break;
        }
        let _ = writeln!(told, "{:>6}  {line}", index + 1);
        last = index + 1;
    }
    let head = if first == 0 && last == all.len() {
        format!("Its {} lines:", all.len())
    } else {
        format!(
            "Its lines {} to {last}, of {}; read the file for the rest:",
            first + 1,
            all.len()
        )
    };
    format!("{head}\n{}", told.trim_end_matches('\n'))
}

/// What changed in `diff`, as its agent is told it: each file, with how
/// many lines it gained and lost, then the lines that changed, as Git
/// writes them.
fn changes(diff: &cox_git::changes::Diff) -> String {
    use cox_git::changes::Kind;
    let top = diff.top.display();
    if diff.files.is_empty() {
        return format!("Nothing changed in {top} {}.", diff.since.said());
    }
    let (added, removed) = diff.counts();
    let mut told = format!(
        "What changed in {top} {}: {} files, +{added} -{removed}.",
        diff.since.said(),
        diff.files.len()
    );
    for file in &diff.files {
        let _ = write!(told, "\n{} {}", file.how.letter(), file.path.display());
        if let Some(was) = &file.was {
            let _ = write!(told, " (was {})", was.display());
        }
        if file.binary {
            told.push_str(" binary");
        } else {
            let _ = write!(told, " +{} -{}", file.added, file.removed);
        }
    }
    let mut lines = String::new();
    for file in &diff.files {
        let _ = writeln!(lines, "\n--- {}", file.path.display());
        for line in &file.lines {
            let mark = match line.kind {
                Kind::Stretch => "@@ ",
                Kind::Same => " ",
                Kind::Added => "+",
                Kind::Removed => "-",
            };
            let _ = writeln!(lines, "{mark}{}", line.text);
        }
    }
    let _ = write!(told, "\n{}", cut(lines.trim_end_matches('\n')));
    told
}

/// `text`, or its first [`MOST_TEXT`] characters, saying that the rest
/// is left out.
fn cut(text: &str) -> String {
    match text.char_indices().nth(MOST_TEXT) {
        Some((at, _)) => format!("{}\n... the rest is left out", &text[..at]),
        None => text.to_owned(),
    }
}

/// The last of `lines` that fit in [`MOST_TEXT`] characters, as a
/// terminal's, whose end says how what ran in it went.
fn last_lines(lines: &[String]) -> String {
    let mut from = lines.len();
    let mut length = 0;
    while from > 0 && length + lines[from - 1].len() < MOST_TEXT {
        from -= 1;
        length += lines[from].len() + 1;
    }
    lines[from..].join("\n")
}

/// What its agent is answered, of the screen told as `listed`, once
/// the window was asked what `of` shows, and answered `glance`, or
/// nothing: `of` is "the tab" or "the whole window".
fn seen(listed: &str, of: &str, glance: Option<Glance>) -> Result<Sight, String> {
    let looked = match glance {
        Some(Glance::Seen(Looked { view, .. })) => view,
        Some(Glance::Same) => {
            return Err(format!(
                "{listed}\n\nThe window did not tell what {of} shows in time. Call see_screen \
                 again."
            ));
        }
        Some(Glance::Refused(Unlooked::NoStage | Unlooked::NoTab)) => {
            return Err(format!(
                "{listed}\n\nThe window has that tab no more: what it shows changed as you \
                 asked. Call see_screen again."
            ));
        }
        Some(Glance::Refused(Unlooked::NotLive)) => {
            return Err(format!(
                "{listed}\n\nThe window has no picture of {of} to tell now. On a Mac, a picture \
                 of the whole window needs the human to let Cox record the screen, in System \
                 Settings."
            ));
        }
        Some(Glance::NoWindow) | None => return Err(NO_WINDOW.to_owned()),
    };
    Ok(match looked {
        View::Text { lines } => Sight {
            text: format!(
                "{listed}\n\nWhat {of} shows, its last lines:\n{}",
                last_lines(&lines)
            ),
            jpeg: None,
        },
        View::Picture {
            width,
            height,
            jpeg,
        } => Sight {
            text: format!(
                "{listed}\n\nWhat {of} shows is the picture that follows, {width} by {height} \
                 pixels."
            ),
            jpeg: Some(jpeg),
        },
    })
}

impl Daemon {
    /// What the window shows the human now, or nothing while no window
    /// is there.
    pub(in crate::daemon) fn screen(&self) -> Option<Screen> {
        self.window.as_ref()?;
        let shown = self.shown.and_then(|key| self.slot(key));
        let index = shown.map_or(self.chosen, |slot| slot.project);
        let project = self.projects.get(index)?;
        let folder = project.folder.clone();
        let tabs = self
            .kept_stage(&folder)
            .inspect_err(|error| tracing::error!("the stage's tabs cannot be read: {error:#}"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let tab = tabs
            .tabs
            .get(tabs.shown)
            .map(|tab| (tabs.id(tabs.shown), tab.clone()));
        let over = self.over.map(|over| match over {
            Over::Settings => Covers::Settings,
            Over::NewProject => Covers::NewProject,
            Over::Project { project } => Covers::Project(
                self.projects
                    .iter()
                    .find(|other| other.id == Some(project))
                    .map_or_default(|other| other.name.clone()),
            ),
        });
        Some(Screen {
            project: (index != 0).then(|| project.name.clone()),
            chat: shown.and_then(|slot| Some((slot.name.clone(), slot.kept?.number()))),
            float: self
                .standing
                .as_ref()
                .is_some_and(super::Standing::float_open),
            over,
            folder,
            tabs: tabs.tabs.len(),
            tab,
        })
    }

    /// What the human has before them of the window now.
    pub(in crate::daemon) fn before(&self) -> Before {
        self.screen()
            .map_or(Before::NoWindow, |screen| Before::Screen(Box::new(screen)))
    }

    /// Answers the standing thread's agent what the human's screen
    /// shows, as it asks with `see_screen`: of the tab shown, or of the
    /// whole window, as `what` says. With no window there, that none
    /// is.
    pub(in crate::daemon) fn see_screen(
        &mut self,
        what: Sees,
        answer: oneshot::Sender<Result<Sight, String>>,
    ) {
        let Some(screen) = self.screen() else {
            answer.send(Err(NO_WINDOW.to_owned())).ok();
            return;
        };
        let listed = format!("Cox's window on the Mac shows now:\n{}", screen.listed());
        let (id, tab) = match (what, screen.tab) {
            (Sees::Window, _) => {
                let glanced = self.glance(|id| FromDaemon::LookAtWindow { id, width: WIDEST });
                spawn(async move {
                    let seen = seen(&listed, "the whole window", glanced.await.ok().flatten());
                    answer.send(seen).ok();
                })
                .detach();
                return;
            }
            (Sees::Tab, None) => {
                answer
                    .send(Ok(Sight {
                        text: listed,
                        jpeg: None,
                    }))
                    .ok();
                return;
            }
            (Sees::Tab, Some(tab)) => tab,
        };
        match has(&tab) {
            Has::Window => {
                let folder = screen.folder;
                let glanced = self.glance(|ask| FromDaemon::Look {
                    id: ask,
                    folder,
                    tab: id,
                    after: 0,
                    width: WIDEST,
                });
                spawn(async move {
                    let seen = seen(&listed, "the tab", glanced.await.ok().flatten());
                    answer.send(seen).ok();
                })
                .detach();
            }
            Has::Coxd(asked) => {
                spawn(async move {
                    let said = tokio::task::spawn_blocking(move || read(&asked)).await;
                    answer
                        .send(match said {
                            Ok(said) => Ok(Sight {
                                text: format!("{listed}\n\n{said}"),
                                jpeg: None,
                            }),
                            Err(error) => Err(format!("the tab was not read: {error}")),
                        })
                        .ok();
                })
                .detach();
            }
            Has::NoOne => {
                let text = format!("{listed}\n\nCox reads you no more of this tab than that.");
                answer.send(Ok(Sight { text, jpeg: None })).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            project: Some("shop".to_owned()),
            chat: Some(("Fix the cart".to_owned(), 12)),
            float: true,
            over: None,
            folder: PathBuf::from("/projects/shop"),
            tabs: 3,
            tab: Some((
                "4".parse().unwrap(),
                KeptTab::Page {
                    url: "cox://map/#c4/coxd".to_owned(),
                    title: "Map".to_owned(),
                },
            )),
        }
    }

    #[test]
    fn the_screen_is_told_by_its_project_its_chat_its_tab_and_what_covers_it() {
        assert_eq!(
            Before::Screen(Box::new(screen())).told(),
            format!(
                "{SCREEN}\n\
                 - project chosen: shop, in /projects/shop\n\
                 - chat shown: \"Fix the cart\" (chat 12)\n\
                 - tab shown on the stage, of 3: Cox's own page \"map\" (cox://map/#c4/coxd)\n\
                 - the float of their conversation with you is open"
            )
        );
        let bare = Screen {
            project: None,
            chat: None,
            float: false,
            over: Some(Covers::Settings),
            tabs: 0,
            tab: None,
            ..screen()
        };
        assert_eq!(
            Before::Screen(Box::new(bare)).told(),
            format!(
                "{SCREEN}\n\
                 - no project chosen: Cox's own chats, in no project\n\
                 - chat shown: none\n\
                 - tab shown on the stage: none, it has no tab\n\
                 - open over all of it: the settings"
            )
        );
        assert_eq!(Before::NoWindow.told(), NO_WINDOW);
    }

    #[test]
    fn the_screen_is_told_under_no_word_the_fake_agent_takes_for_a_cue() {
        for said in [SCREEN, NO_WINDOW] {
            for cue in ["wait", "questions", "permission"] {
                assert!(
                    !said
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word.to_lowercase().starts_with(cue)),
                    "{cue}: {said}"
                );
            }
            assert!(!said.contains("  "), "{said}");
        }
        assert!(SCREEN.contains("call see_screen"), "{SCREEN}");
    }

    #[test]
    fn each_kind_of_tab_is_told_by_what_it_is_of() {
        let path = PathBuf::from("/projects/shop/src/cart.rs");
        let told = |tab| tab_told(&tab);
        let page = |url: &str, title: &str| KeptTab::Page {
            url: url.to_owned(),
            title: title.to_owned(),
        };
        assert_eq!(
            told(page("https://example.com/a", "An example")),
            "the web page \"An example\" (https://example.com/a)"
        );
        assert_eq!(
            told(page("https://example.com/a", "")),
            "the web page https://example.com/a"
        );
        assert_eq!(
            told(page("cox://activity/", "Activity")),
            "Cox's own page \"activity\" (cox://activity/)"
        );
        assert_eq!(
            told(page("cox://contract/#cart", "Contracts")),
            "Cox's own page \"contract\" (cox://contract/#cart)"
        );
        assert_eq!(
            told(KeptTab::Markdown { path: path.clone() }),
            "the Markdown file /projects/shop/src/cart.rs"
        );
        assert_eq!(
            told(KeptTab::File {
                path: path.clone(),
                lines: Some(Lines { first: 3, last: 9 }),
                branch: Some(OnBranch {
                    repository: PathBuf::from("/projects/shop"),
                    branch: "cart".to_owned(),
                }),
            }),
            "the file /projects/shop/src/cart.rs, as the branch cart has it, at lines 3 to 9"
        );
        assert_eq!(
            told(KeptTab::Terminal {
                title: " ".to_owned()
            }),
            "a terminal"
        );
        assert_eq!(
            told(KeptTab::Terminal {
                title: "make".to_owned()
            }),
            "a terminal, titled \"make\""
        );
        assert_eq!(
            told(KeptTab::Changes {
                folder: PathBuf::from("/projects/shop"),
                checkouts: Vec::new(),
                branches: Vec::new(),
            }),
            "what changed in the files of /projects/shop"
        );
        assert_eq!(
            told(KeptTab::MacWindow {
                app: "Preview".to_owned(),
                title: "cart.png".to_owned(),
            }),
            "the window \"cart.png\" of the Mac's app Preview"
        );
        assert_eq!(
            told(KeptTab::Android {
                device: "Pixel".to_owned()
            }),
            "the Android device \"Pixel\""
        );
    }

    #[test]
    fn the_window_has_what_runs_in_a_tab_and_coxd_reads_what_is_on_disk() {
        let page = |url: &str| KeptTab::Page {
            url: url.to_owned(),
            title: String::new(),
        };
        for window in [
            page("https://example.com/"),
            page("cox://map/#c4"),
            page("cox://activity/"),
            KeptTab::Terminal {
                title: String::new(),
            },
            KeptTab::MacWindows,
            KeptTab::AndroidDevices,
            KeptTab::MacWindow {
                app: "Preview".to_owned(),
                title: String::new(),
            },
            KeptTab::Android {
                device: "Pixel".to_owned(),
            },
        ] {
            assert_eq!(has(&window), Has::Window, "{window:?}");
        }
        let path = PathBuf::from("/projects/shop/notes.md");
        assert_eq!(
            has(&KeptTab::Markdown { path: path.clone() }),
            Has::Coxd(Read::File {
                path: path.clone(),
                lines: None,
                branch: None,
            })
        );
        let lines = Some(Lines { first: 2, last: 3 });
        assert_eq!(
            has(&KeptTab::File {
                path: path.clone(),
                lines,
                branch: None,
            }),
            Has::Coxd(Read::File {
                path,
                lines,
                branch: None,
            })
        );
        assert_eq!(
            has(&KeptTab::Changes {
                folder: PathBuf::from("/projects/shop"),
                checkouts: Vec::new(),
                branches: Vec::new(),
            }),
            Has::Coxd(Read::Changes {
                folder: PathBuf::from("/projects/shop"),
            })
        );
        assert_eq!(
            has(&KeptTab::Diagram {
                source: "graph TD".to_owned(),
            }),
            Has::Coxd(Read::Diagram {
                source: "graph TD".to_owned(),
            })
        );
        assert_eq!(
            has(&KeptTab::Flow {
                call: "call-1".to_owned(),
            }),
            Has::NoOne
        );
    }

    #[test]
    fn a_file_is_read_with_its_lines_numbered_around_those_it_is_shown_at() {
        let folder = crate::testing::TempDir::new();
        let path = folder.path().join("cart.rs");
        std::fs::write(&path, "fn total() {\n    0\n}\n").unwrap();
        let file = |lines| Read::File {
            path: path.clone(),
            lines,
            branch: None,
        };
        assert_eq!(
            read(&file(None)),
            "Its 3 lines:\n     1  fn total() {\n     2      0\n     3  }"
        );

        let long = (1..=4000).fold(String::new(), |mut long, line| {
            let _ = writeln!(long, "line {line}");
            long
        });
        std::fs::write(&path, &long).unwrap();
        let from_the_top = read(&file(None));
        assert!(
            from_the_top.starts_with("Its lines 1 to "),
            "{}",
            &from_the_top[..40]
        );
        assert!(from_the_top.len() <= MOST_TEXT + 100);
        let around = read(&file(Some(Lines {
            first: 3000,
            last: 3001,
        })));
        assert!(
            around.starts_with("Its lines 2900 to "),
            "{}",
            &around[..40]
        );
        assert!(around.contains("\n  3000  line 3000\n"));

        std::fs::remove_file(&path).unwrap();
        assert!(read(&file(None)).starts_with("The file cannot be read: "));
    }

    #[test]
    fn what_the_window_answers_a_look_is_told_as_text_or_as_a_picture() {
        let text = seen(
            "listed",
            "the tab",
            Some(Glance::Seen(Looked {
                seq: 5,
                view: View::Text {
                    lines: vec!["$ make".to_owned(), "ok".to_owned()],
                },
            })),
        )
        .unwrap();
        assert_eq!(
            text.text,
            "listed\n\nWhat the tab shows, its last lines:\n$ make\nok"
        );
        assert_eq!(text.jpeg, None);

        let picture = seen(
            "listed",
            "the whole window",
            Some(Glance::Seen(Looked {
                seq: 5,
                view: View::Picture {
                    width: 1440,
                    height: 900,
                    jpeg: "anVzdA==".to_owned(),
                },
            })),
        )
        .unwrap();
        assert_eq!(
            picture.text,
            "listed\n\nWhat the whole window shows is the picture that follows, 1440 by 900 \
             pixels."
        );
        assert_eq!(picture.jpeg.as_deref(), Some("anVzdA=="));

        for (glance, says) in [
            (
                Some(Glance::Same),
                "did not tell what the tab shows in time",
            ),
            (
                Some(Glance::Refused(Unlooked::NoTab)),
                "has that tab no more",
            ),
            (
                Some(Glance::Refused(Unlooked::NotLive)),
                "has no picture of the tab",
            ),
            (Some(Glance::NoWindow), "is not open on the Mac now"),
            (None, "is not open on the Mac now"),
        ] {
            let why = seen("listed", "the tab", glance).unwrap_err();
            assert!(why.contains(says), "{why}");
        }
    }

    #[test]
    fn a_terminal_s_lines_are_told_from_the_end_within_what_an_agent_reads() {
        let lines: Vec<String> = (0..10_000).map(|line| format!("line {line}")).collect();
        let told = last_lines(&lines);
        assert!(told.len() <= MOST_TEXT, "{}", told.len());
        assert!(told.ends_with("line 9999"));
        assert_eq!(last_lines(&lines[..2]), "line 0\nline 1");
    }
}
