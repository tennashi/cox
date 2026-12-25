//! What Cox keeps of a stage: the tabs it had open, in their order, which
//! was shown, and which chat each is of. Not what runs in them: a page is
//! kept by its address, a file by its path, the tab of a file not chosen
//! yet by what the tree beside it shows, what changed in the project's files as such, the map
//! of the project by where it is open, an Android emulator by the device
//! it runs, a window of another app on the Mac by its app and title, the
//! lists of the devices and of the windows as such, and a terminal only as
//! having been there.
//!
//! A stage is of a project, by its folder, wherever each of its chats
//! works: in a checkout of the project, or apart from it, as in a
//! sketch. Each tab is of the project, as a page the human opened, or of
//! one of the stage's chats: the chat whose agent opened it, or that was
//! shown as the human opened a file or a terminal.
//!
//! A tab goes by a name on its stage, its [`TabId`], which the window
//! gives it, for what is away from the window, as the human's phone, to
//! name it by; and how such a place sees a tab of each kind is one rule,
//! [`KeptTab::seeing`].

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::store::ChatId;

/// The folder of the worktrees Cox makes, in a project's own: each in a
/// folder of the name of the directory it is a checkout of. The chats
/// that work in one are on their project's stage.
pub const WORKTREES: &str = "worktrees";

/// Whether `folder` is where Cox makes a worktree of the project in
/// `project`, by the shape of its path.
#[must_use]
pub fn is_worktree_of(folder: &Path, project: &Path) -> bool {
    folder
        .strip_prefix(project.join(WORKTREES))
        .is_ok_and(|rest| rest.components().count() == 2)
}
/// A stage's tabs, each of a chat, as `Of` names the chats: as they are
/// kept, by the numbers the chats are kept by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptTabs<Of = ChatId> {
    pub tabs: Vec<KeptTab>,
    /// The index of the tab shown.
    pub shown: usize,
    /// The chat each tab is of, in the order of the tabs, or `None` for a
    /// tab of no chat.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<Option<Of>>,
    /// The name of each tab, in the order of the tabs, as the window gave
    /// them; none for tabs kept before they had names (see [`Self::id`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<TabId>,
    /// The greatest name the stage ever gave, that of a tab closed since
    /// too, so that it gives none again; none for tabs kept before the
    /// stage kept it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given: Option<TabId>,
}

impl<Of> Default for KeptTabs<Of> {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            shown: 0,
            owners: Vec::new(),
            ids: Vec::new(),
            given: None,
        }
    }
}

impl<Of> KeptTabs<Of> {
    /// The name of the tab at `index`: the one the window gave it, or,
    /// for tabs kept before they had names, its place among them, from 1.
    /// The window, as it opens the tabs again, and whatever reads them
    /// kept both name them by this, so that they name them alike.
    #[must_use]
    pub fn id(&self, index: usize) -> TabId {
        if self.ids.len() == self.tabs.len() {
            self.ids[index]
        } else {
            TabId(index as u64 + 1)
        }
    }

    /// The place among the tabs of the one named `id`, if it is there
    /// still.
    #[must_use]
    pub fn place(&self, id: TabId) -> Option<usize> {
        (0..self.tabs.len()).find(|&index| self.id(index) == id)
    }

    /// The greatest name among the tabs, or none for no tabs.
    #[must_use]
    pub fn greatest(&self) -> Option<TabId> {
        (0..self.tabs.len()).map(|index| self.id(index)).max()
    }
}

impl<Of> KeptTabs<Of> {
    /// Takes in the tabs of `other`, another stage's, after its own, each
    /// of the chat it was of, under names of this stage's own, past every
    /// name it gave: the tabs of the stage a worktree had, before its
    /// project's stage held them (see [`WORKTREES`]). The tab shown stays.
    /// A page of Cox's own that this stage has already does not come
    /// along (see [`Self::without_repeats`]): each stage opened the
    /// Activity page first, so every worktree's had one.
    pub fn absorb(&mut self, other: Self) {
        let mut ids: Vec<TabId> = (0..self.tabs.len()).map(|index| self.id(index)).collect();
        let mut names = TabIds::past(self);
        let mut owners = other.owners;
        owners.resize_with(other.tabs.len(), || None);
        ids.extend(other.tabs.iter().map(|_| names.give()));
        self.owners.resize_with(self.tabs.len(), || None);
        self.owners.extend(owners);
        self.tabs.extend(other.tabs);
        self.ids = ids;
        self.given = names.given();
        *self = std::mem::take(self).without_repeats();
    }

    /// The tabs that are of a chat, without those of none, for another
    /// stage to take in (see [`Self::absorb`]): the names they went by
    /// stay behind, as that stage gives them its own.
    #[must_use]
    pub fn of_chats(self) -> Self {
        let mut owners = self.owners;
        owners.resize_with(self.tabs.len(), || None);
        let (tabs, owners) = self
            .tabs
            .into_iter()
            .zip(owners)
            .filter(|(_, owner)| owner.is_some())
            .unzip();
        Self {
            tabs,
            owners,
            ..Self::default()
        }
    }

    /// The same tabs, but each page of Cox's own once: of the tabs of no
    /// chat that show the page at one `cox:` address, the first stays.
    /// Such a page is one for the whole stage, so a second tab of it
    /// shows nothing the first does not, while it runs as the first does.
    /// A tab of a chat stays, as does a page of the web open twice, which
    /// the human may have opened so. The tabs left keep the names they
    /// had, none of which the stage gives again, and the tab shown stays
    /// shown: for a page that goes, the one that stays at its address is.
    #[must_use]
    pub fn without_repeats(self) -> Self {
        let mut first: HashMap<&str, usize> = HashMap::new();
        let stays: Vec<bool> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| match tab {
                KeptTab::Page { url, .. }
                    if url.starts_with(OF_COX)
                        && self.owners.get(index).is_none_or(Option::is_none) =>
                {
                    *first.entry(url).or_insert(index) == index
                }
                _ => true,
            })
            .collect();
        if !stays.contains(&false) {
            return self;
        }
        let shown = match self.tabs.get(self.shown) {
            Some(KeptTab::Page { url, .. }) if !stays[self.shown] => first[url.as_str()],
            _ => self.shown,
        };
        self.only(&stays, shown)
    }

    /// The tabs `stays` says stay, in their order, each of the chat it
    /// was of and under the name it had, with the tab at `shown` among
    /// them shown. The stage gives none of the names again, those of the
    /// tabs that go neither.
    fn only(self, stays: &[bool], shown: usize) -> Self {
        let ids = (0..self.tabs.len())
            .filter(|index| stays[*index])
            .map(|index| self.id(index))
            .collect();
        let given = TabIds::past(&self).given();
        let mut owners = self.owners;
        owners.resize_with(self.tabs.len(), || None);
        Self {
            ids,
            given,
            shown: stays.iter().take(shown).filter(|stays| **stays).count(),
            owners: owners
                .into_iter()
                .zip(stays)
                .filter_map(|(owner, stays)| stays.then_some(owner))
                .collect(),
            tabs: self
                .tabs
                .into_iter()
                .zip(stays)
                .filter_map(|(tab, stays)| stays.then_some(tab))
                .collect(),
        }
    }
}

impl<Of: Copy> KeptTabs<Of> {
    /// The chat the tab at `index` is of, if it is of one.
    #[must_use]
    pub fn owner(&self, index: usize) -> Option<Of> {
        self.owners.get(index).copied().flatten()
    }

    /// The same tabs but those of the chats `done` says are done, which
    /// closed with their chats (a chat done has no tab on a stage), under
    /// the names they had, none of which the stage gives again. The tab
    /// shown stays shown; or, closed, the one before it is, or the first.
    #[must_use]
    pub fn without(self, done: impl Fn(Of) -> bool) -> Self {
        let stays: Vec<bool> = (0..self.tabs.len())
            .map(|index| !self.owner(index).is_some_and(&done))
            .collect();
        if !stays.contains(&false) {
            return self;
        }
        let shown = if stays.get(self.shown) == Some(&true) {
            self.shown
        } else {
            (0..self.shown.min(stays.len()))
                .rev()
                .find(|index| stays[*index])
                .unwrap_or(0)
        };
        self.only(&stays, shown)
    }

    /// The same tabs, each of the chat `to` names for the chat it is of,
    /// or of none when `to` names none.
    pub fn owned<To>(self, to: impl Fn(Of) -> Option<To>) -> KeptTabs<To> {
        KeptTabs {
            owners: self
                .owners
                .into_iter()
                .map(|owner| owner.and_then(&to))
                .collect(),
            tabs: self.tabs,
            shown: self.shown,
            ids: self.ids,
            given: self.given,
        }
    }
}

/// The name of a tab on its stage, which the window gives it as it opens
/// and keeps with it: no two tabs of a stage go by the same, and a tab
/// keeps its own as the others open, close and move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(u64);

/// What names the tabs of a stage as they open: each one past the
/// greatest name the stage had so far, so that no name is given twice,
/// whichever tabs closed since.
#[derive(Clone, Copy, Debug, Default)]
pub struct TabIds {
    greatest: Option<TabId>,
}

impl TabIds {
    /// What names the tabs that open on a stage after `kept`, the tabs it
    /// had: past all of them, those that do not open again too, and past
    /// every name the stage gave before, as `kept` has the greatest.
    #[must_use]
    pub fn past<Of>(kept: &KeptTabs<Of>) -> Self {
        Self {
            greatest: kept.greatest().max(kept.given),
        }
    }

    /// The greatest name given so far, for the stage to keep with its
    /// tabs.
    #[must_use]
    pub fn given(&self) -> Option<TabId> {
        self.greatest
    }

    /// The name of the tab that opens now.
    pub fn give(&mut self) -> TabId {
        let id = TabId(self.greatest.map_or(1, |greatest| greatest.0 + 1));
        self.greatest = Some(id);
        id
    }
}

impl fmt::Display for TabId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for TabId {
    type Err = std::num::ParseIntError;

    fn from_str(said: &str) -> Result<Self, Self::Err> {
        said.parse().map(Self)
    }
}

/// One tab, by what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeptTab {
    /// A page of the browser.
    Page { url: String, title: String },
    /// A Markdown file, by its absolute path.
    Markdown { path: PathBuf },
    /// A terminal, with the title it last had.
    Terminal { title: String },
    /// A file shown as it is written, such as code, by its absolute path,
    /// with the lines it was shown at, if any; or, with `branch`, the file
    /// of that path on a branch no checkout has, read from Git, whose
    /// path is as if the repository's own checkout had it.
    File {
        path: PathBuf,
        lines: Option<Lines>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<OnBranch>,
    },
    /// A file not chosen yet, beside the tree of the project's files. The
    /// folders open in the tree, by their absolute paths, are those it
    /// opens with, which a stage kept before the tree was beside the tabs
    /// of files; it keeps none now. The tree shows the directory of the
    /// project the human chose, by its name, if they chose one, in the
    /// checkout they chose of it, as `checkouts` has the folder of each,
    /// by the directory's name, or on the branch no checkout has they
    /// chose of it, as `branches` has its name.
    Files {
        open: Vec<PathBuf>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        checkouts: Vec<(String, PathBuf)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        branches: Vec<(String, String)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shown: Option<String>,
    },
    /// What changed in the files of the Git repository of a folder, by
    /// its absolute path, as Git tells it, with the checkout of each of
    /// its repositories the human chose to see, if they chose one: by the
    /// name of the project's directory it is, or none for the repository
    /// the folder is in, the checkout's folder; or the branch no checkout
    /// has, by its name, whose commits they chose to see.
    Changes {
        folder: PathBuf,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        checkouts: Vec<(Option<String>, PathBuf)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        branches: Vec<(Option<String>, String)>,
    },
    /// The flow of one tool call through Cox, the call by the id the
    /// agent gave it.
    Flow { call: String },
    /// An Android emulator, by the virtual device it runs, as `emulator
    /// -avd` takes its name.
    Android { device: String },
    /// The Android emulator's virtual devices, listed.
    AndroidDevices,
    /// A window of another app on the Mac, by its app's name and its
    /// title, as it had them.
    MacWindow { app: String, title: String },
    /// The windows of the Mac's other apps, listed.
    MacWindows,
    /// A Mermaid diagram of a reply, by its source.
    Diagram { source: String },
}

/// Where the page of the Map plugin is, on the stage: a tab at an address
/// under it shows the project's map, at what follows `#`.
const MAP_PAGE: &str = "cox://map/";

/// Where the page of the Activity plugin is, on the stage.
const ACTIVITY_PAGE: &str = "cox://activity/";

/// What the address of every page of Cox's own starts with, as those of
/// its plugins: a page of the stage as a whole, not of the web.
const OF_COX: &str = "cox://";

/// How a tab is seen away from the window, as on the human's phone: as
/// what coxd reads itself of what the tab is kept by, whether a window
/// runs or not, or as what only the window has, a picture or text of what
/// runs in the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seeing<'a> {
    /// A Markdown file, drawn as Markdown.
    Markdown { path: &'a Path },
    /// A file's lines, numbered, at `lines` if it was shown at any; on
    /// disk, or of a branch no checkout has.
    Read {
        path: &'a Path,
        lines: Option<Lines>,
        branch: Option<&'a OnBranch>,
    },
    /// What changed in the files of the repository of `folder`.
    Diff { folder: &'a Path },
    /// A Mermaid diagram, drawn from its source.
    Diagram { source: &'a str },
    /// The project's map, at `at`: the map's name and the nodes open in
    /// it, as the Map page's address has them after `#`.
    Map { at: &'a str },
    /// What goes on in the projects.
    Activity,
    /// The tree of the files of the folder the stage works in, at what
    /// the tab chose to show of it: the checkout or the branch chosen of
    /// each of its directories, and the directory shown (see
    /// [`KeptTab::Files`]).
    Files {
        checkouts: &'a [(String, PathBuf)],
        branches: &'a [(String, String)],
        shown: Option<&'a str>,
    },
    /// The flow of one tool call through Cox, the call by the id the
    /// agent gave it, as the logs of Cox's runs have it.
    Flow { call: &'a str },
    /// A picture of what the tab shows, which only the window has.
    Picture,
    /// The text of what the tab shows, which only the window has.
    Text,
}

impl Seeing<'_> {
    /// What the kind of seeing goes by, as a page that shows the tab is
    /// told it, to choose what draws it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Markdown { .. } => "markdown",
            Self::Read { .. } => "read",
            Self::Diff { .. } => "diff",
            Self::Diagram { .. } => "diagram",
            Self::Map { .. } => "map",
            Self::Activity => "activity",
            Self::Files { .. } => "files",
            Self::Flow { .. } => "flow",
            Self::Picture => "picture",
            Self::Text => "text",
        }
    }
}

impl KeptTab {
    /// How the tab is seen away from the window. Every kind says so
    /// here, so that a new kind does not build until it does.
    #[must_use]
    pub fn seeing(&self) -> Seeing<'_> {
        match self {
            Self::Page { url, .. } => {
                if let Some(rest) = url.strip_prefix(MAP_PAGE) {
                    let at = rest.split_once('#').map_or("", |(_, at)| at);
                    Seeing::Map { at }
                } else if url.starts_with(ACTIVITY_PAGE) {
                    Seeing::Activity
                } else {
                    Seeing::Picture
                }
            }
            Self::Markdown { path } => Seeing::Markdown { path },
            Self::File {
                path,
                lines,
                branch,
            } => Seeing::Read {
                path,
                lines: *lines,
                branch: branch.as_ref(),
            },
            Self::Changes { folder, .. } => Seeing::Diff { folder },
            Self::Diagram { source } => Seeing::Diagram { source },
            Self::Files {
                checkouts,
                branches,
                shown,
                ..
            } => Seeing::Files {
                checkouts,
                branches,
                shown: shown.as_deref(),
            },
            Self::Flow { call } => Seeing::Flow { call },
            Self::MacWindow { .. } | Self::Android { .. } => Seeing::Picture,
            Self::Terminal { .. } | Self::MacWindows | Self::AndroidDevices => Seeing::Text,
        }
    }
}

/// A branch of a repository, by its short name, whose files Cox reads
/// from Git, as no checkout has it on disk: the repository by the folder
/// of its own checkout.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OnBranch {
    pub repository: PathBuf,
    pub branch: String,
}

/// Lines of a file, as people number them: from 1, the last included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lines {
    pub first: usize,
    pub last: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_of_the_chat_its_owner_names() {
        let kept: KeptTabs<u64> =
            serde_json::from_str(r#"{"tabs":[{"markdown":{"path":"/p/a.md"}}],"shown":0}"#)
                .unwrap();
        assert_eq!(kept.owner(0), None);
        let owned = KeptTabs {
            owners: vec![Some(7_u64)],
            ..kept
        };
        let json = serde_json::to_string(&owned).unwrap();
        assert!(json.contains(r#""owners":[7]"#), "{json}");
        assert_eq!(owned.owned(|chat| Some(chat + 1)).owner(0), Some(8));
    }

    #[test]
    fn the_tabs_of_a_chat_done_are_gone_and_the_others_stay_as_they_were() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"markdown":{"path":"/p/a.md"}},{"terminal":{"title":"sh"}},"mac_windows",{"page":{"url":"file:///p/mock.html","title":"Mock"}}],"shown":2,"owners":[7,null,8,7],"ids":[5,2,6,9]}"#,
        )
        .unwrap();

        let open = kept.clone().without(|_| false);
        assert_eq!(open, kept, "with no chat done, nothing changes");

        let left = kept.clone().without(|chat| chat == 7);
        let ids: Vec<String> = (0..2).map(|index| left.id(index).to_string()).collect();
        assert_eq!(ids, ["2", "6"], "the tabs left keep their names");
        assert_eq!([left.owner(0), left.owner(1)], [None, Some(8)]);
        assert_eq!(left.shown, 1, "the tab shown is shown still");
        assert_eq!(
            TabIds::past(&left).give().to_string(),
            "10",
            "no name of a tab closed is given again"
        );

        let shown_closed = kept.clone().without(|chat| chat == 8);
        assert_eq!(shown_closed.shown, 1, "the tab before the one shown");
        assert_eq!(shown_closed.tabs.len(), 3);

        let none = kept.without(|_| true);
        assert_eq!(none.tabs.len(), 1, "the project's tab stays");
        assert_eq!(none.shown, 0);
    }

    #[test]
    fn tabs_kept_before_they_had_names_keep_their_places_as_names_once_a_chat_s_are_gone() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"terminal":{"title":"sh"}},"mac_windows","android_devices"],"shown":0,"owners":[7,null,null]}"#,
        )
        .unwrap();

        let left = kept.without(|chat| chat == 7);

        let ids: Vec<String> = (0..2).map(|index| left.id(index).to_string()).collect();
        assert_eq!(ids, ["2", "3"]);
        assert_eq!(left.shown, 0, "the first, with none before the one shown");
        assert_eq!(TabIds::past(&left).give().to_string(), "4");
    }

    #[test]
    fn a_stage_takes_in_another_s_tabs_under_names_of_its_own() {
        let mut project: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"markdown":{"path":"/p/a.md"}},"mac_windows"],"shown":1,"ids":[5,2],"given":8}"#,
        )
        .unwrap();
        let worktree: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"terminal":{"title":"sh"}},"android_devices"],"shown":1,"owners":[7,null],"ids":[5,1]}"#,
        )
        .unwrap();

        project.absorb(worktree);

        let ids: Vec<String> = (0..4).map(|index| project.id(index).to_string()).collect();
        assert_eq!(ids, ["5", "2", "9", "10"], "past every name it gave");
        assert_eq!(project.given, Some("10".parse().unwrap()));
        assert_eq!(project.shown, 1, "the tab shown stays");
        let owners: Vec<_> = (0..4).map(|index| project.owner(index)).collect();
        assert_eq!(owners, [None, None, Some(7), None]);
        assert_eq!(
            project.tabs[2],
            KeptTab::Terminal {
                title: "sh".to_owned()
            }
        );
    }

    #[test]
    fn tabs_kept_before_they_had_names_keep_their_places_as_a_stage_takes_in_another_s() {
        let mut project: KeptTabs<u64> =
            serde_json::from_str(r#"{"tabs":["mac_windows","android_devices"],"shown":0}"#)
                .unwrap();
        let worktree: KeptTabs<u64> =
            serde_json::from_str(r#"{"tabs":[{"terminal":{"title":"sh"}}],"shown":0}"#).unwrap();

        project.absorb(worktree);

        let ids: Vec<String> = (0..3).map(|index| project.id(index).to_string()).collect();
        assert_eq!(ids, ["1", "2", "3"]);
    }

    #[test]
    fn a_page_of_cox_of_no_chat_is_on_a_stage_once() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},{"page":{"url":"https://docs/","title":"Docs"}},{"page":{"url":"cox://activity/","title":"Activity"}},{"terminal":{"title":"sh"}},{"page":{"url":"cox://map/","title":"Map"}},{"page":{"url":"cox://activity/","title":"Activity"}},{"page":{"url":"cox://map/","title":"Map"}},{"markdown":{"path":"/p/a.md"}}],"shown":5,"owners":[null,null,null,7,null,null,null,8],"ids":[1,3,4,6,9,12,13,16],"given":20}"#,
        )
        .unwrap();
        let names = |tabs: &KeptTabs<u64>| -> Vec<String> {
            (0..tabs.tabs.len())
                .map(|index| tabs.id(index).to_string())
                .collect()
        };

        let once = kept.clone().without_repeats();

        assert_eq!(
            names(&once),
            ["1", "3", "6", "9", "16"],
            "under their names"
        );
        let owners: Vec<_> = (0..5).map(|index| once.owner(index)).collect();
        assert_eq!(owners, [None, None, Some(7), None, Some(8)]);
        assert_eq!(once.given, kept.given, "no name is given again");
        assert_eq!(once.shown, 0, "the page that stays at the address shown");
        assert_eq!(once.clone().without_repeats(), once, "once is enough");

        let shown_after = KeptTabs { shown: 7, ..kept }.without_repeats();
        assert_eq!(shown_after.shown, 4, "the tab shown is shown still");
        assert_eq!(names(&shown_after), ["1", "3", "6", "9", "16"]);
    }

    #[test]
    fn a_web_page_twice_and_the_pages_of_chats_stay() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"https://docs/","title":"Docs"}},{"page":{"url":"https://docs/","title":"Docs"}},{"page":{"url":"cox://map/","title":"Map"}},{"page":{"url":"cox://map/","title":"Map"}},{"page":{"url":"cox://map/#use:app","title":"Map"}},{"terminal":{"title":"sh"}},{"terminal":{"title":"sh"}},"mac_windows","mac_windows"],"shown":3,"owners":[null,null,7,8,null,null,null,null,null],"ids":[1,2,3,4,5,6,7,8,9],"given":9}"#,
        )
        .unwrap();

        assert_eq!(kept.clone().without_repeats(), kept);
    }

    #[test]
    fn tabs_kept_before_they_had_names_keep_their_places_as_names_once_a_page_is_there_once() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},"mac_windows",{"page":{"url":"cox://activity/","title":"Activity"}},"android_devices"],"shown":2}"#,
        )
        .unwrap();

        let once = kept.without_repeats();

        let ids: Vec<String> = (0..3).map(|index| once.id(index).to_string()).collect();
        assert_eq!(ids, ["1", "2", "4"]);
        assert_eq!(once.shown, 0);
        assert_eq!(TabIds::past(&once).give().to_string(), "5");

        let unnamed: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},"mac_windows"],"shown":1}"#,
        )
        .unwrap();
        assert_eq!(
            unnamed.clone().without_repeats(),
            unnamed,
            "a row with no page twice is kept as it was"
        );
    }

    #[test]
    fn a_stage_takes_in_another_s_tabs_but_the_pages_of_cox_it_has() {
        let mut project: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},{"page":{"url":"https://docs/","title":"Docs"}}],"shown":1,"ids":[1,2],"given":2}"#,
        )
        .unwrap();
        let worktree: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"page":{"url":"cox://activity/","title":"Activity"}},{"page":{"url":"https://docs/","title":"Docs"}},{"page":{"url":"cox://map/","title":"Map"}},{"terminal":{"title":"sh"}}],"shown":0,"owners":[null,null,null,7],"ids":[1,2,3,4]}"#,
        )
        .unwrap();

        project.absorb(worktree);

        let urls: Vec<&str> = project
            .tabs
            .iter()
            .map(|tab| match tab {
                KeptTab::Page { url, .. } => url.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(
            urls,
            [
                "cox://activity/",
                "https://docs/",
                "https://docs/",
                "cox://map/",
                ""
            ]
        );
        assert_eq!(project.owner(4), Some(7));
        assert_eq!(project.shown, 1, "the tab shown stays");
        let mut ids: Vec<_> = (0..5).map(|index| project.id(index)).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5, "no two tabs go by the same name");
        assert!(project.given >= project.greatest());
    }

    #[test]
    fn a_worktree_of_a_project_is_told_by_the_shape_of_its_path() {
        let project = Path::new("/work/shop");
        assert!(is_worktree_of(
            Path::new("/work/shop/worktrees/app/fix"),
            project
        ));
        assert!(!is_worktree_of(
            Path::new("/work/shop/worktrees/app"),
            project
        ));
        assert!(!is_worktree_of(
            Path::new("/work/shop/worktrees/app/fix/src"),
            project
        ));
        assert!(!is_worktree_of(
            Path::new("/work/shop/directories/app"),
            project
        ));
        assert!(!is_worktree_of(
            Path::new("/work/other/worktrees/app/fix"),
            project
        ));
        assert!(!is_worktree_of(project, project));
    }

    #[test]
    fn tabs_kept_before_they_had_names_go_by_their_places() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"markdown":{"path":"/p/a.md"}},"mac_windows",{"terminal":{"title":"sh"}}],"shown":1}"#,
        )
        .unwrap();
        let ids: Vec<String> = (0..3).map(|index| kept.id(index).to_string()).collect();
        assert_eq!(ids, ["1", "2", "3"]);
        assert_eq!(kept.place("2".parse().unwrap()), Some(1));
        assert_eq!(kept.place("4".parse().unwrap()), None);
        assert_eq!(kept.greatest(), Some("3".parse().unwrap()));
        assert!(
            !serde_json::to_string(&kept).unwrap().contains("ids"),
            "a row with no names is kept as it was"
        );
    }

    #[test]
    fn tabs_keep_the_names_the_window_gave_them() {
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"markdown":{"path":"/p/a.md"}},"mac_windows"],"shown":0,"owners":[7,null],"ids":[5,2]}"#,
        )
        .unwrap();
        assert_eq!(kept.id(0).to_string(), "5");
        assert_eq!(kept.place("2".parse().unwrap()), Some(1));
        assert_eq!(kept.place("1".parse().unwrap()), None);
        let owned = kept.clone().owned(|chat| Some(chat + 1));
        assert_eq!(owned.ids, kept.ids);
        let json = serde_json::to_string(&kept).unwrap();
        assert!(json.contains(r#""ids":[5,2]"#), "{json}");
        assert_eq!(serde_json::from_str::<KeptTabs<u64>>(&json).unwrap(), kept);
    }

    #[test]
    fn a_stage_gives_no_name_twice() {
        let mut ids = TabIds::default();
        let given: Vec<String> = (0..3).map(|_| ids.give().to_string()).collect();
        assert_eq!(given, ["1", "2", "3"]);

        // After the tabs kept, whatever their order, and whichever of
        // them open again.
        let kept: KeptTabs<u64> = serde_json::from_str(
            r#"{"tabs":[{"terminal":{"title":"sh"}},"mac_windows"],"shown":0,"ids":[5,2]}"#,
        )
        .unwrap();
        let mut ids = TabIds::past(&kept);
        assert_eq!(ids.give().to_string(), "6");
        assert_eq!(ids.give().to_string(), "7");

        // After tabs kept before they had names, past their places.
        let unnamed: KeptTabs<u64> =
            serde_json::from_str(r#"{"tabs":["mac_windows","android_devices"],"shown":0}"#)
                .unwrap();
        assert_eq!(TabIds::past(&unnamed).give().to_string(), "3");
    }

    #[test]
    fn a_name_is_not_given_again_once_its_tab_closed_and_the_stage_opened_again() {
        let terminal = || KeptTab::Terminal {
            title: "sh".to_owned(),
        };
        let mut ids = TabIds::default();
        let mut kept: KeptTabs<u64> = KeptTabs {
            tabs: vec![terminal(), terminal(), terminal()],
            ids: (0..3).map(|_| ids.give()).collect(),
            ..KeptTabs::default()
        };
        // The tab named last closes, and the stage is kept, then opens
        // again from what was kept.
        let closed = kept.ids.pop().unwrap();
        kept.tabs.pop();
        kept.given = ids.given();
        let json = serde_json::to_string(&kept).unwrap();
        let again: KeptTabs<u64> = serde_json::from_str(&json).unwrap();
        assert_eq!(again, kept);
        let next = TabIds::past(&again).give();
        assert!(next > closed, "{next} is past {closed}");
        assert_eq!(again.owned(Some).given, kept.given);

        // A row kept before the stage kept the greatest reads as it did,
        // and is kept as it was.
        let before = r#"{"tabs":[{"terminal":{"title":"sh"}}],"shown":0,"ids":[2]}"#;
        let old: KeptTabs<u64> = serde_json::from_str(before).unwrap();
        assert_eq!(old.given, None);
        assert_eq!(TabIds::past(&old).give().to_string(), "3");
        assert_eq!(serde_json::to_string(&old).unwrap(), before);
    }

    #[test]
    fn every_kind_of_tab_says_how_it_is_seen_away_from_the_window() {
        let page = |url: &str| KeptTab::Page {
            url: url.to_owned(),
            title: String::new(),
        };
        let seen = |tab: &KeptTab| tab.seeing().name();
        assert_eq!(
            page("cox://map/?x=1#use:app/store").seeing(),
            Seeing::Map {
                at: "use:app/store"
            }
        );
        assert_eq!(page("cox://map/").seeing(), Seeing::Map { at: "" });
        assert_eq!(seen(&page("cox://activity/")), "activity");
        assert_eq!(seen(&page("cox://wiki/")), "picture");
        assert_eq!(seen(&page("http://localhost:5173/")), "picture");
        let file = KeptTab::File {
            path: PathBuf::from("/p/a.rs"),
            lines: Some(Lines { first: 3, last: 4 }),
            branch: None,
        };
        assert_eq!(
            file.seeing(),
            Seeing::Read {
                path: Path::new("/p/a.rs"),
                lines: Some(Lines { first: 3, last: 4 }),
                branch: None,
            }
        );
        let files: KeptTab = serde_json::from_str(
            r#"{"files":{"open":["/p/src"],"checkouts":[["app","/p/w"]],"branches":[["lib","side"]],"shown":"lib"}}"#,
        )
        .unwrap();
        assert_eq!(
            files.seeing(),
            Seeing::Files {
                checkouts: &[("app".to_owned(), PathBuf::from("/p/w"))],
                branches: &[("lib".to_owned(), "side".to_owned())],
                shown: Some("lib"),
            }
        );
        let kinds = [
            (r#"{"markdown":{"path":"/p/a.md"}}"#, "markdown"),
            (r#"{"changes":{"folder":"/p"}}"#, "diff"),
            (r#"{"diagram":{"source":"graph TD"}}"#, "diagram"),
            (r#"{"flow":{"call":"c1"}}"#, "flow"),
            (r#"{"files":{"open":[]}}"#, "files"),
            (r#"{"terminal":{"title":"sh"}}"#, "text"),
            (r#""mac_windows""#, "text"),
            (r#""android_devices""#, "text"),
            (r#"{"mac_window":{"app":"Notes","title":"a"}}"#, "picture"),
            (r#"{"android":{"device":"Pixel"}}"#, "picture"),
        ];
        for (kept, name) in kinds {
            let tab: KeptTab = serde_json::from_str(kept).unwrap();
            assert_eq!(seen(&tab), name, "{kept}");
        }
    }

    #[test]
    fn a_tab_of_files_keeps_the_folder_chosen() {
        let kept: KeptTab = serde_json::from_str(r#"{"files":{"open":[]}}"#).unwrap();
        assert_eq!(
            kept,
            KeptTab::Files {
                open: Vec::new(),
                checkouts: Vec::new(),
                branches: Vec::new(),
                shown: None,
            }
        );
        assert_eq!(
            serde_json::to_string(&kept).unwrap(),
            r#"{"files":{"open":[]}}"#
        );
        let chosen = KeptTab::Files {
            open: Vec::new(),
            checkouts: vec![("app".to_owned(), PathBuf::from("/p/worktrees/app/b"))],
            branches: vec![("notes".to_owned(), "side".to_owned())],
            shown: Some("app".to_owned()),
        };
        let json = serde_json::to_string(&chosen).unwrap();
        assert_eq!(serde_json::from_str::<KeptTab>(&json).unwrap(), chosen);
    }

    #[test]
    fn a_tab_of_a_file_keeps_the_branch_it_is_from() {
        let json = r#"{"file":{"path":"/p/a.rs","lines":null}}"#;
        let kept: KeptTab = serde_json::from_str(json).unwrap();
        assert_eq!(
            kept,
            KeptTab::File {
                path: PathBuf::from("/p/a.rs"),
                lines: None,
                branch: None,
            }
        );
        assert_eq!(serde_json::to_string(&kept).unwrap(), json);
        let on = KeptTab::File {
            path: PathBuf::from("/p/a.rs"),
            lines: None,
            branch: Some(OnBranch {
                repository: PathBuf::from("/p"),
                branch: "side".to_owned(),
            }),
        };
        let json = serde_json::to_string(&on).unwrap();
        assert_eq!(serde_json::from_str::<KeptTab>(&json).unwrap(), on);
    }

    #[test]
    fn a_tab_of_changes_keeps_the_checkouts_chosen() {
        let kept: KeptTab = serde_json::from_str(r#"{"changes":{"folder":"/p"}}"#).unwrap();
        assert_eq!(
            kept,
            KeptTab::Changes {
                folder: PathBuf::from("/p"),
                checkouts: Vec::new(),
                branches: Vec::new(),
            }
        );
        assert_eq!(
            serde_json::to_string(&kept).unwrap(),
            r#"{"changes":{"folder":"/p"}}"#
        );
        let chosen = KeptTab::Changes {
            folder: PathBuf::from("/p"),
            checkouts: vec![(Some("app".to_owned()), PathBuf::from("/p/worktrees/app/b"))],
            branches: vec![(None, "side".to_owned())],
        };
        let json = serde_json::to_string(&chosen).unwrap();
        assert_eq!(serde_json::from_str::<KeptTab>(&json).unwrap(), chosen);
    }
}
