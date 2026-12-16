//! What a chat this Cox runs for its home elsewhere, a guest, gets of
//! Cox's own tools: one table, [`reach`], which gives a guest no tool it
//! does not list, so that a tool added later reaches no guest until it
//! is listed here.

use super::{RAW_KEEP, RAW_READ, RAW_SEARCH, RUN_COMMAND, WIKI_READ, WIKI_SEARCH, WIKI_WRITE};

/// Where a tool of Cox's own is done for a guest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Here, as for a chat of this Cox's own.
    Here,
    /// Its home's, which keeps what the tool works on: a guest does not
    /// get it, and is told so.
    Home,
    /// Nowhere: no guest gets it.
    Never,
}

/// Where `tool` is done for a guest. A command runs here, where the
/// guest's work is.
#[must_use]
pub fn reach(tool: &str) -> Reach {
    match tool {
        RUN_COMMAND => Reach::Here,
        WIKI_SEARCH | WIKI_READ | WIKI_WRITE | RAW_KEEP | RAW_SEARCH | RAW_READ => Reach::Home,
        _ => Reach::Never,
    }
}

/// The tools a guest gets of those named in `asked`, or of all of them:
/// those [`reach`] says are done here.
#[must_use]
pub fn for_guest(asked: Option<&[String]>) -> Vec<String> {
    reaching(asked, Reach::Here)
}

/// The tools of those named in `asked`, or of all of them, that are done
/// at a guest's home, which a guest is told it does not get.
#[must_use]
pub fn at_home(asked: Option<&[String]>) -> Vec<String> {
    reaching(asked, Reach::Home)
}

fn reaching(asked: Option<&[String]>, reach_of: Reach) -> Vec<String> {
    super::tools(asked, false, super::Seat::Project)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool.get("name")?.as_str())
        .filter(|name| reach(name) == reach_of)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(tools: &[&str]) -> Vec<String> {
        tools.iter().map(|&tool| tool.to_owned()).collect()
    }

    #[test]
    fn a_guest_gets_of_the_tools_asked_for_only_those_done_here() {
        assert_eq!(for_guest(None), named(&[RUN_COMMAND]), "all asked for");
        assert_eq!(
            for_guest(Some(&named(&["show_file", RUN_COMMAND, "agent"]))),
            named(&[RUN_COMMAND])
        );
        assert_eq!(
            for_guest(Some(&named(&["show_media", WIKI_READ]))),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_wiki_and_the_sources_are_its_home_s() {
        let mut home = at_home(None);
        home.sort();
        assert_eq!(
            home,
            named(&[
                RAW_KEEP,
                RAW_READ,
                RAW_SEARCH,
                WIKI_READ,
                WIKI_SEARCH,
                WIKI_WRITE
            ])
        );
        assert_eq!(
            at_home(Some(&named(&[WIKI_READ, RUN_COMMAND]))),
            named(&[WIKI_READ])
        );
    }

    #[test]
    fn a_tool_the_table_does_not_list_reaches_no_guest() {
        for tool in [
            "show_markdown",
            "show_trace",
            "show_contract",
            "check_trace",
            "record_mutation",
            "check_model",
            "mac_window_click",
            "android_tap",
            "no_such_tool",
        ] {
            assert_eq!(reach(tool), Reach::Never, "{tool}");
        }
    }
}
