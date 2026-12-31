//! The phone's page: the files a phone's browser runs, in `page`, built
//! into Cox as they are, and the tags coxd serves them by. coxd's phone
//! server answers a phone with them; nothing here listens or knows who
//! asks.
//!
//! The scripts are checked as the phone runs them, by the tests in
//! `tests`, which Node.js runs (see `cargo xtask ci`).
//!
//! The scripts are in folders, one over another (see [`FILES`]):
//! `tsconfig.json` at the top of the repository has a map's indexer read
//! them, with the repository's TypeScript.

use sha2::{Digest as _, Sha256};

/// A script of the page at `$at`, as one of the [`FILES`].
macro_rules! script {
    ($at:literal) => {
        ($at, SCRIPT, include_str!(concat!("../page", $at)))
    };
}

/// A stylesheet of the page at `$at`, as one of the [`FILES`].
macro_rules! style {
    ($at:literal) => {
        ($at, STYLE, include_str!(concat!("../page", $at)))
    };
}

/// The page's files, built into Cox: its path, its type, and what it
/// holds. The scripts are in folders that import downward only, in the
/// order they are listed in here (see `tests/layers.test.js`).
pub const FILES: &[(&str, &str, &str)] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_str!("../page/index.html"),
    ),
    script!("/main/draw.js"),
    script!("/main/hear.js"),
    script!("/main/start.js"),
    script!("/screens/activity.js"),
    script!("/screens/chat.js"),
    script!("/screens/conversation.js"),
    script!("/screens/home.js"),
    script!("/regions/compose.js"),
    script!("/regions/head.js"),
    script!("/regions/pulse.js"),
    script!("/regions/push.js"),
    script!("/viewers/changes.js"),
    script!("/viewers/details.js"),
    script!("/viewers/frame.js"),
    script!("/viewers/habits.js"),
    script!("/viewers/look.js"),
    script!("/viewers/queue.js"),
    script!("/viewers/settings.js"),
    script!("/viewers/shown.js"),
    script!("/viewers/stage.js"),
    script!("/viewers/wakes.js"),
    script!("/parts/entries.js"),
    script!("/parts/code.js"),
    script!("/parts/command.js"),
    script!("/parts/lines.js"),
    script!("/parts/markdown.js"),
    script!("/parts/proposals.js"),
    script!("/parts/shown.js"),
    script!("/kit/dom.js"),
    script!("/kit/open.js"),
    script!("/kit/redraw.js"),
    script!("/kit/state.js"),
    script!("/kit/telemetry.js"),
    script!("/kit/wire.js"),
    script!("/readings/bubbles.js"),
    script!("/readings/fresh.js"),
    script!("/readings/inline.js"),
    script!("/readings/pulse.js"),
    script!("/readings/queue.js"),
    script!("/readings/stretches.js"),
    script!("/readings/words.js"),
    style!("/base.css"),
    style!("/pair.css"),
    style!("/regions/head.css"),
    style!("/screens/home.css"),
    style!("/screens/conversation.css"),
    style!("/viewers/wakes.css"),
    style!("/regions/pulse.css"),
    style!("/screens/messages.css"),
    style!("/kit/sheet.css"),
    style!("/viewers/details.css"),
    style!("/viewers/queue.css"),
    style!("/parts/said.css"),
    style!("/parts/markdown.css"),
    style!("/parts/entries.css"),
    style!("/parts/code.css"),
    style!("/parts/command.css"),
    style!("/viewers/frame.css"),
    style!("/viewers/changes.css"),
    style!("/regions/compose.css"),
    style!("/viewers/shown.css"),
    style!("/viewers/stage.css"),
    style!("/viewers/settings.css"),
    style!("/regions/sides.css"),
    style!("/screens/activity.css"),
    style!("/viewers/habits.css"),
    (WORKER, SCRIPT, include_str!("../page/worker/sw.js")),
    (
        "/manifest.webmanifest",
        "application/manifest+json",
        include_str!("../page/manifest.webmanifest"),
    ),
    (
        "/icon.svg",
        "image/svg+xml",
        include_str!("../../coxd/assets/app-icon.svg"),
    ),
];

/// The type of a script, as the [`FILES`] say it.
const SCRIPT: &str = "text/javascript; charset=utf-8";

/// The type of a stylesheet, as the [`FILES`] say it.
const STYLE: &str = "text/css; charset=utf-8";

/// The page's own file, which names the others.
pub const PAGE: &str = "/";

/// The stylesheets of the page that pairs a phone, which coxd writes
/// itself: the ground every page of Cox's stands on, which the page's
/// file names first too, and that page's own look, which no other has.
pub const PAIRING: &[&str] = &["/base.css", "/pair.css"];

/// The script the page's file names, which imports the others.
pub const START: &str = "/main/start.js";

/// The service worker, which the browser asks for by its path alone, as
/// what it runs under is the folder it is asked for in: all of the page.
/// Its file is in `page/worker`.
pub const WORKER: &str = "/sw.js";

/// What starts the path of a file asked for by the page's tag, as
/// `/v/<tag>/main/start.js`.
const BY_TAG: &str = "/v/";

/// The tag of a file that holds `bytes`: the start of their SHA-256.
#[must_use]
pub fn tag_of(bytes: &[u8]) -> String {
    let sum = format!("{:x}", Sha256::digest(bytes));
    sum[..16].to_owned()
}

/// The tag of the page: of every one of the [`FILES`], so that it is
/// another once any of them is. Not of the window's colors, which a page
/// reads again without being another page.
#[must_use]
pub fn page_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| {
        let mut files = String::new();
        for (at, _, holds) in FILES {
            files.push_str(at);
            files.push('=');
            files.push_str(&tag_of(holds.as_bytes()));
            files.push('\n');
        }
        tag_of(files.as_bytes())
    })
}

/// The path of the file at `at` by the page's tag, as the page names it:
/// `/v/<tag>/main/start.js` for `/main/start.js`. A file under it never changes, since
/// another page has another tag, and a script there names the scripts
/// beside it by the same tag.
#[must_use]
pub fn by_tag(at: &str) -> String {
    format!("{BY_TAG}{}{at}", page_tag())
}

/// The tag a file is asked for by, and the file's own path, of `path`:
/// `("0123456789abcdef", "/kit/dom.js")` of `/v/0123456789abcdef/kit/dom.js`.
/// None of a path that names no tag.
#[must_use]
pub fn tagged(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix(BY_TAG)?;
    let slash = rest.find('/')?;
    Some((&rest[..slash], &rest[slash..]))
}

/// What the file at `at` holds and its type, if the page names it by its
/// tag: any of the [`FILES`] but the page's own and the service worker,
/// which a phone asks for by their paths each time.
#[must_use]
pub fn named_by_tag(at: &str) -> Option<(&'static str, &'static str)> {
    FILES
        .iter()
        .find(|(path, _, _)| *path == at && *path != PAGE && *path != WORKER)
        .map(|(_, kind, holds)| (*kind, *holds))
}

/// Where the page's file says the page's own tag, and where it has none.
const UNTAGGED: &str = r#"<meta name="page-tag" content="">"#;

/// `page`, the page's file, as a phone is served it: saying its own tag
/// (see [`page_tag`]), naming each file by that tag (see [`by_tag`]),
/// and the window's colors, which change as the human changes them, by
/// `theme`, the tag of what they are now.
///
/// Each script the page's file does not name itself, it is made to load
/// ahead, as a module: those are the ones the page's scripts import, and
/// a phone would otherwise learn of each only once it read the one that
/// imports it, one trip to coxd after another.
#[must_use]
pub fn versioned(page: &str, theme: &str) -> String {
    let tagged = format!(r#"<meta name="page-tag" content="{}">"#, page_tag());
    let ahead: Vec<String> = FILES
        .iter()
        .filter(|(at, kind, _)| *kind == SCRIPT && *at != WORKER)
        .filter(|(at, _, _)| !page.contains(&format!("\"{at}\"")))
        .map(|(at, _, _)| format!("<link rel=\"modulepreload\" href=\"{}\">\n", by_tag(at)))
        .collect();
    let ahead = ahead.concat();
    let mut page = page.replacen(UNTAGGED, &tagged, 1);
    for (at, _, _) in FILES {
        if *at != PAGE && *at != WORKER {
            page = page.replace(&format!("\"{at}\""), &format!("\"{}\"", by_tag(at)));
        }
    }
    page = page.replace("\"/theme.css\"", &format!("\"/theme.css?v={theme}\""));
    page.replacen("</head>", &format!("{ahead}</head>"), 1)
}

/// What the file at `at`, a path of the [`FILES`], holds.
#[must_use]
pub fn file(at: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(path, _, _)| *path == at)
        .map(|(_, _, holds)| *holds)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    /// What a phone gets of coxd by a path of its own that is no file of
    /// the page: the window's colors, and the icon of a home screen.
    const SERVED_BESIDE: &[&str] = &["/theme.css", "/apple-touch-icon.png"];

    /// The files under `folder`, by their paths from `from`, as `/app.js`.
    fn files_in(folder: &Path, from: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files_in(&path, from, found);
            } else {
                let at = path.strip_prefix(from).unwrap().to_str().unwrap();
                found.insert(format!("/{}", at.replace('\\', "/")));
            }
        }
    }

    /// What follows each `before` in `text`, up to the `"` that ends it.
    fn quoted<'t>(text: &'t str, before: &str) -> Vec<&'t str> {
        text.match_indices(before)
            .filter_map(|(at, _)| text[at + before.len()..].split('"').next())
            .collect()
    }

    /// The path `named`, as a script at `from` names a file beside it:
    /// `/a/c.js` of `../c.js` from `/a/b/d.js`.
    fn beside(from: &str, named: &str) -> String {
        let mut parts: Vec<&str> = from.split('/').skip(1).collect();
        parts.pop();
        for part in named.split('/') {
            match part {
                "." => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part),
            }
        }
        format!("/{}", parts.join("/"))
    }

    /// The files the script `holds`, at `at`, imports, by their paths.
    fn imports(at: &str, holds: &str) -> Vec<String> {
        let mut named = Vec::new();
        for line in holds.lines().map(str::trim_start) {
            // The last line of an import that names what it takes on
            // lines of their own starts with the brace that ends them.
            let import = ["import ", "export ", "} from "]
                .iter()
                .any(|start| line.starts_with(start));
            let from = line.find(" from \"").map(|at| at + 7);
            let bare = line.strip_prefix("import \"").map(|_| 8);
            if let Some(start) = from.or(bare).filter(|_| import)
                && let Some(name) = line[start..].split('"').next()
            {
                named.push(beside(at, name));
            }
        }
        named
    }

    #[test]
    fn every_file_of_the_page_is_built_into_cox() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("page");
        let mut there = BTreeSet::new();
        files_in(&folder, &folder, &mut there);
        // The page's own file is at the folder's path, and the icon is
        // the app's, kept with coxd's.
        // The service worker is asked for at the top of the page, whatever
        // folder its file is in.
        assert!(there.remove("/index.html") && there.remove("/worker/sw.js"));
        there.extend([PAGE, WORKER, "/icon.svg"].map(str::to_owned));
        let built: BTreeSet<String> = FILES.iter().map(|(at, _, _)| (*at).to_owned()).collect();
        assert_eq!(built, there);
        assert_eq!(built.len(), FILES.len(), "a path is listed twice");
    }

    #[test]
    fn a_file_is_typed_by_what_its_name_ends_with() {
        for (at, kind, _) in FILES {
            let ends = at.rsplit('.').next().unwrap();
            let typed = match ends {
                "/" => "text/html; charset=utf-8",
                "js" => "text/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "webmanifest" => "application/manifest+json",
                "svg" => "image/svg+xml",
                other => panic!("{at} ends with {other}, which has no type"),
            };
            assert_eq!(*kind, typed, "{at}");
        }
    }

    #[test]
    fn what_the_page_and_its_scripts_name_is_a_file_of_the_page() {
        let page = file(PAGE).unwrap();
        let mut named: Vec<(String, String)> = Vec::new();
        for before in ["href=\"", "src=\""] {
            for name in quoted(page, before) {
                if name != "#" {
                    named.push((PAGE.to_owned(), name.to_owned()));
                }
            }
        }
        for (at, _, holds) in FILES.iter().filter(|(_, kind, _)| *kind == SCRIPT) {
            for name in imports(at, holds) {
                named.push(((*at).to_owned(), name));
            }
        }
        assert!(named.len() > 1, "the page names its files: {named:?}");
        for (from, name) in named {
            assert!(
                file(&name).is_some() || SERVED_BESIDE.contains(&name.as_str()),
                "{from} names {name}, which is no file of the page"
            );
        }
    }

    #[test]
    fn every_stylesheet_is_named_by_the_page_or_by_the_page_that_pairs_a_phone() {
        let page = file(PAGE).unwrap();
        let linked = quoted(page, "<link rel=\"stylesheet\" href=\"");
        // The window's colors first, then the ground the rest stands on.
        assert_eq!(linked[..2], ["/theme.css", PAIRING[0]], "{linked:?}");
        for (at, _, _) in FILES.iter().filter(|(_, kind, _)| *kind == STYLE) {
            let named = linked.iter().filter(|name| *name == at).count();
            let pairs = PAIRING[1..].contains(at);
            assert_eq!(named, usize::from(!pairs), "{at}: {linked:?}");
        }
        for at in PAIRING {
            assert!(file(at).is_some(), "{at}");
        }
    }

    #[test]
    fn the_page_served_names_every_file_by_the_pages_tag() {
        let page = versioned(file(PAGE).unwrap(), "0123456789abcdef");
        assert!(page.contains(&format!(
            r#"<meta name="page-tag" content="{}">"#,
            page_tag()
        )));
        assert!(
            page.contains(r#""/theme.css?v=0123456789abcdef""#),
            "{page}"
        );
        for (at, _, _) in FILES {
            let named = page.contains(&format!("\"{}\"", by_tag(at)));
            let bare = page.contains(&format!("\"{at}\""));
            // The page names neither itself, nor the service worker,
            // nor the look of the page that pairs a phone.
            if *at == PAGE || *at == WORKER || PAIRING[1..].contains(at) {
                assert!(!named, "{at}: {page}");
            } else {
                assert!(named && !bare, "{at}: {page}");
            }
        }
    }

    #[test]
    fn the_scripts_the_page_does_not_name_are_loaded_ahead_as_modules() {
        let page = "<head><meta name=\"page-tag\" content=\"\">\n\
                    <script type=\"module\" src=\"/main/start.js\"></script>\n</head><body></body>";
        let served = versioned(page, "t");
        let (head, _) = served.split_once("</head>").unwrap();
        for (at, _, _) in FILES.iter().filter(|(_, kind, _)| *kind == SCRIPT) {
            let ahead = format!("<link rel=\"modulepreload\" href=\"{}\">", by_tag(at));
            let loaded = head.matches(&ahead).count();
            let expected = usize::from(*at != START && *at != WORKER);
            assert_eq!(loaded, expected, "{at}: {served}");
        }
        assert!(served.contains(&format!("src=\"{}\"", by_tag(START))));
    }

    #[test]
    fn a_path_by_a_tag_reads_as_the_tag_and_the_files_path() {
        assert_eq!(tagged(&by_tag(START)), Some((page_tag(), START)));
        assert_eq!(tagged("/v/old/a/b.js"), Some(("old", "/a/b.js")));
        assert_eq!(tagged("/v/old"), None);
        assert_eq!(tagged("/app.js"), None);
        assert_eq!(tagged("/events"), None);
        assert!(named_by_tag(START).is_some());
        assert!(named_by_tag(PAGE).is_none());
        assert!(named_by_tag(WORKER).is_none());
        assert!(named_by_tag("/events").is_none());
    }

    #[test]
    fn a_script_names_a_file_beside_it_from_its_own_folder() {
        assert_eq!(beside("/start.js", "./pulse.js"), "/pulse.js");
        assert_eq!(beside("/a/b/d.js", "../c.js"), "/a/c.js");
        let holds = "import { a } from \"./a.js\";\nimport \"./b.js\";\n\
                     export { c } from \"../c.js\";\nimport {\n  d,\n} from \"./d.js\";\nconst from = \" from \\\"./no.js\\\"\";\n";
        assert_eq!(
            imports("/x/y.js", holds),
            ["/x/a.js", "/x/b.js", "/c.js", "/x/d.js"]
        );
    }
}
