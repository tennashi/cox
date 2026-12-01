//! What each chat's agent is told first, ahead of the first line the
//! human sends: what the chat's project is, as the human set it, how the
//! human works with Cox, whatever the project, what the project's
//! `COX.md` says, the index of the project's own wiki, then the project's
//! other chats.
//!
//! How the human works is the `COX.md` of their workflow's folder (see
//! [`crate::settings::workflow`]), or, when they keep none, Cox's own
//! (`instructions/cox.md`), which says when to use Cox's tools, such as
//! when to try work out in a sketch. The tools themselves only say what
//! they do, so that how they are used is the human's to set.

use std::path::{Path, PathBuf};

/// The file in a project's folder that holds its instructions, and in the
/// human's workflow, theirs.
pub const INSTRUCTIONS_FILE: &str = "COX.md";

/// How Cox would have the agent use its tools, for a human who says
/// nothing of their own.
const COX: &str = include_str!("instructions/cox.md");

/// The most of the index of the project's wiki the agent is told, in
/// characters: past it, the end is left out.
const WIKI_INDEX_LENGTH: usize = 8000;

/// How what the agent is told of Cox's own starts, which tells it apart
/// from the rest of a prompt.
pub const COX_START: &str = "How to work with Cox, from Cox itself";

/// What the agent is told first, part by part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instructions {
    parts: Vec<Part>,
}

/// One part of what the agent is told first.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    whose: Whose,
    text: String,
}

/// Whose instructions a part is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Whose {
    /// What the project of this name is, as the human set it.
    About(String),
    /// The index of the project's own wiki, in the folder at the path.
    Wiki(PathBuf),
    /// The project's other chats, a line each.
    Chats,
    /// What the standing thread is.
    Standing,
    /// The projects, as the standing thread's agent is told them.
    Projects,
    /// Cox's own, for a human who keeps none.
    Cox,
    /// The human's, for every project, from the file at the path.
    Human(PathBuf),
    /// The project's, from the file at the path.
    Project(PathBuf),
}

impl Instructions {
    /// What the agent of a chat that works in `folder` is told first: the
    /// human's instructions, kept in their workflow's folder, or else
    /// Cox's, then those of the project, in `folder`.
    #[must_use]
    pub fn read(folder: &Path) -> Self {
        Self::read_with(folder, Some(crate::settings::workflow().as_path()))
    }

    /// What an agent that is not a chat's, as a goal's judge, is told
    /// first: only the instructions of the project, in `folder`, since how
    /// the human works with Cox's tools is for the chats' agents, which
    /// have them. `None` when the project has none.
    #[must_use]
    pub fn project(folder: &Path) -> Option<Self> {
        let (path, text) = file(&folder.join(INSTRUCTIONS_FILE))?;
        Some(Self {
            parts: vec![Part {
                whose: Whose::Project(path),
                text,
            }],
        })
    }

    /// As [`Self::read`], with the human's workflow in `workflow`.
    #[must_use]
    pub fn read_with(folder: &Path, workflow: Option<&Path>) -> Self {
        let human = workflow
            .and_then(|workflow| file(&workflow.join(INSTRUCTIONS_FILE)))
            .map_or_else(
                || Part {
                    whose: Whose::Cox,
                    text: COX.to_owned(),
                },
                |(path, text)| Part {
                    whose: Whose::Human(path),
                    text,
                },
            );
        let project = file(&folder.join(INSTRUCTIONS_FILE)).map(|(path, text)| Part {
            whose: Whose::Project(path),
            text,
        });
        Self {
            parts: std::iter::once(human).chain(project).collect(),
        }
    }

    /// The instructions with what the project named `name` is, `about`,
    /// ahead of the rest, when it says.
    #[must_use]
    pub fn about(mut self, name: &str, about: Option<&str>) -> Self {
        if let Some(about) = about.map(str::trim).filter(|about| !about.is_empty()) {
            self.parts.insert(
                0,
                Part {
                    whose: Whose::About(name.to_owned()),
                    text: about.to_owned(),
                },
            );
        }
        self
    }

    /// The instructions with `index`, the index of the project's own wiki
    /// in the folder `root`, after the rest, when it lists any page.
    #[must_use]
    pub fn wiki(mut self, root: &Path, index: Option<&str>) -> Self {
        let Some(index) = index.map(str::trim).filter(|index| index.contains("[[")) else {
            return self;
        };
        let text = if index.chars().count() > WIKI_INDEX_LENGTH {
            let kept: String = index.chars().take(WIKI_INDEX_LENGTH).collect();
            format!("{kept}\n[… the rest is left out: find it with wiki_search]")
        } else {
            index.to_owned()
        };
        self.parts.push(Part {
            whose: Whose::Wiki(root.to_owned()),
            text,
        });
        self
    }

    /// The instructions with the project's other chats, `chats`, a line
    /// each, after the rest, when it has any.
    #[must_use]
    pub fn chats(mut self, chats: &[String]) -> Self {
        if !chats.is_empty() {
            self.parts.push(Part {
                whose: Whose::Chats,
                text: chats.join("\n"),
            });
        }
        self
    }

    /// The instructions of the standing thread's agent: what it is,
    /// `stance`, then the projects it tells the human's lines apart by,
    /// `projects`, after the rest, in place of what a chat is told of its
    /// project.
    #[must_use]
    pub fn standing(mut self, stance: &str, projects: &str) -> Self {
        self.parts.push(Part {
            whose: Whose::Standing,
            text: stance.to_owned(),
        });
        self.parts.push(Part {
            whose: Whose::Projects,
            text: projects.trim_end().to_owned(),
        });
        self
    }

    /// The files the instructions come from, for the human to see which
    /// the agent gets: Cox's own come from none.
    #[must_use]
    pub fn paths(&self) -> Vec<PathBuf> {
        self.parts
            .iter()
            .filter_map(|part| match &part.whose {
                Whose::Cox
                | Whose::About(_)
                | Whose::Wiki(_)
                | Whose::Chats
                | Whose::Standing
                | Whose::Projects => None,
                Whose::Human(path) | Whose::Project(path) => Some(path.clone()),
            })
            .collect()
    }

    /// What the agent gets ahead of the first line the human sends: each
    /// part, with whose it is and where it comes from.
    #[must_use]
    pub fn prompts(&self) -> Vec<String> {
        self.parts.iter().map(Part::prompt).collect()
    }
}

impl Part {
    fn prompt(&self) -> String {
        let from = match &self.whose {
            Whose::About(name) => format!(
                "This chat is in the project {name}. This is what the project is, as the \
                 human set it, for you to keep in mind for the whole session."
            ),
            Whose::Wiki(root) => format!(
                "The index of this project's own wiki, in {}: what the project's chats kept \
                 of what holds only of it, as what the human decided. Before you work on \
                 what a page is of, or ask the human about it, read the page with wiki_read.",
                root.display()
            ),
            Whose::Chats => "The other chats of this project, as the human's list shows them, \
                 each with an agent of its own, at work on a part of the project or done with \
                 it. Before you ask the human what one of them may have settled already, or \
                 take up work one of them did, read what it talked through with read_chat, \
                 giving its number."
                .to_owned(),
            Whose::Standing => "What this chat is, from Cox itself. Where it says otherwise \
                 than what you were told before it, as of tools you do not have, follow it."
                .to_owned(),
            Whose::Projects => "The human's projects, as they stand as this session starts: \
                 each with its folder, what it is, the folder of its own wiki when it has \
                 one, its open pull requests, and its chats that are at work or ask the human \
                 something."
                .to_owned(),
            Whose::Cox => format!(
                "{COX_START}, for every project. Follow it for the whole session, unless the \
                 project's instructions say otherwise."
            ),
            Whose::Human(path) => format!(
                "The human's own instructions, from {}, for every project. Follow them for the \
                 whole session, unless the project's instructions say otherwise.",
                path.display()
            ),
            Whose::Project(path) => format!(
                "The instructions for this project, from {}. Follow them for the whole session.",
                path.display()
            ),
        };
        format!("{from}\n\n{}", self.text)
    }
}

/// The path and text of the instructions in the file at `path`, or `None`
/// when there is no such file, or it holds only white space.
fn file(path: &Path) -> Option<(PathBuf, String)> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::error!("cannot read {}: {error}", path.display());
            return None;
        }
    };
    if text.trim().is_empty() {
        return None;
    }
    Some((path.to_owned(), text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_human_s_instructions_go_ahead_of_the_project_s() {
        let folder = TempDir::new();
        let project = folder.join("project");
        let workflow = folder.join("workflow");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&workflow).unwrap();
        std::fs::write(project.join("COX.md"), "Answer in Japanese.\n").unwrap();
        std::fs::write(workflow.join("COX.md"), "Try vague work in a sketch.\n").unwrap();

        let instructions = Instructions::read_with(&project, Some(&workflow));
        assert_eq!(
            instructions.paths(),
            [workflow.join("COX.md"), project.join("COX.md")]
        );
        let prompts = instructions.prompts();
        assert_eq!(prompts.len(), 2);
        assert!(prompts[0].starts_with("The human's own instructions, from "));
        assert!(prompts[0].contains(&workflow.join("COX.md").display().to_string()));
        assert!(prompts[0].ends_with("\n\nTry vague work in a sketch.\n"));
        assert!(prompts[1].contains(&project.join("COX.md").display().to_string()));
        assert!(prompts[1].ends_with("\n\nAnswer in Japanese.\n"));
    }

    #[test]
    fn a_human_with_no_instructions_gets_cox_s() {
        let folder = TempDir::new();
        let instructions = Instructions::read_with(&folder, Some(&folder.join("workflow")));
        assert_eq!(instructions.paths(), Vec::<PathBuf>::new());
        let prompts = instructions.prompts();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].starts_with(COX_START));
        assert!(prompts[0].contains("start_sketch"));

        // Empty instructions count as none.
        std::fs::write(folder.join("COX.md"), " \n\n").unwrap();
        assert_eq!(
            Instructions::read_with(&folder, Some(&folder)),
            instructions
        );
        assert_eq!(Instructions::read_with(&folder, None), instructions);
    }

    #[test]
    fn what_the_project_is_goes_ahead_of_the_instructions() {
        let folder = TempDir::new();
        std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
        let instructions = Instructions::read_with(&folder, None);

        let about = instructions
            .clone()
            .about("tea", Some(" A shop that sells tea. \n"));
        // Said of no file.
        assert_eq!(about.paths(), instructions.paths());
        let prompts = about.prompts();
        assert_eq!(prompts.len(), 3);
        assert!(prompts[0].starts_with("This chat is in the project tea. "));
        assert!(prompts[0].ends_with("\n\nA shop that sells tea."));
        assert_eq!(prompts[1..], instructions.prompts());

        // A project that says nothing of what it is adds nothing.
        assert_eq!(instructions.clone().about("tea", Some(" ")), instructions);
        assert_eq!(instructions.clone().about("tea", None), instructions);
    }

    #[test]
    fn the_projects_other_chats_go_last() {
        let folder = TempDir::new();
        std::fs::write(folder.join("COX.md"), "Answer in Japanese.\n").unwrap();
        let instructions = Instructions::read_with(&folder, None);
        let chats = vec![
            "- chat 3: \"Cart\", idle".to_owned(),
            "- chat 4: \"Checkout\", at work".to_owned(),
        ];
        let with = instructions.clone().chats(&chats);
        assert_eq!(with.paths(), instructions.paths());
        let prompts = with.prompts();
        assert_eq!(prompts[..prompts.len() - 1], instructions.prompts());
        let last = prompts.last().unwrap();
        assert!(
            last.starts_with("The other chats of this project"),
            "{last}"
        );
        assert!(last.ends_with("\n\n- chat 3: \"Cart\", idle\n- chat 4: \"Checkout\", at work"));
        assert_eq!(instructions.clone().chats(&[]), instructions);
    }

    #[test]
    fn the_index_of_the_projects_wiki_goes_after_the_instructions() {
        let folder = TempDir::new();
        let instructions = Instructions::read_with(&folder, None);
        let root = folder.join("wiki");
        let index = "# Index\n\n- [[shipping|Shipping]]: Only in Japan.\n";
        let with = instructions
            .clone()
            .wiki(&root, Some(index))
            .chats(&["- chat 3: \"Cart\", idle".to_owned()]);
        assert_eq!(with.paths(), instructions.paths());
        let prompts = with.prompts();
        assert_eq!(prompts.len(), instructions.prompts().len() + 2);
        let wiki = &prompts[prompts.len() - 2];
        assert!(
            wiki.starts_with("The index of this project's own wiki, in "),
            "{wiki}"
        );
        assert!(wiki.contains(&root.display().to_string()), "{wiki}");
        assert!(
            wiki.ends_with("- [[shipping|Shipping]]: Only in Japan."),
            "{wiki}"
        );
        // An index that lists no page, or none, adds nothing.
        assert_eq!(
            instructions.clone().wiki(&root, Some("# Index\n")),
            instructions
        );
        assert_eq!(instructions.clone().wiki(&root, None), instructions);
        // A long one is cut.
        let long = format!("- [[a|A]]: {}", "a".repeat(WIKI_INDEX_LENGTH));
        let cut = instructions.clone().wiki(&root, Some(&long)).prompts();
        assert!(cut.last().unwrap().ends_with("find it with wiki_search]"));
    }
}
