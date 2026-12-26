//! The phone's page: the files a phone's browser runs, in `page`, built
//! into Cox as they are, and the tags coxd serves them by. coxd's phone
//! server answers a phone with them; nothing here listens or knows who
//! asks.
//!
//! The scripts are checked as the phone runs them, by the tests in
//! `tests`, which Node.js runs (see `cargo xtask ci`).

use sha2::{Digest as _, Sha256};

/// The page's files, built into Cox: its path, its type, and what it
/// holds.
pub const FILES: &[(&str, &str, &str)] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_str!("../page/index.html"),
    ),
    (
        "/app.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/app.js"),
    ),
    (
        "/app.css",
        "text/css; charset=utf-8",
        include_str!("../page/app.css"),
    ),
    (
        "/habits.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/habits.js"),
    ),
    (
        "/bubbles.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/bubbles.js"),
    ),
    (
        "/queue.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/queue.js"),
    ),
    (
        "/pulse.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/pulse.js"),
    ),
    (
        "/fresh.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/fresh.js"),
    ),
    (
        "/habits.css",
        "text/css; charset=utf-8",
        include_str!("../page/habits.css"),
    ),
    (
        "/sw.js",
        "text/javascript; charset=utf-8",
        include_str!("../page/sw.js"),
    ),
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

/// The page's own file, which names the others.
pub const PAGE: &str = "/";

/// The service worker, which the browser asks for by its path alone, as
/// what it runs under is the folder it is in: all of the page.
pub const WORKER: &str = "/sw.js";

/// What starts the path of a file asked for by the page's tag, as
/// `/v/<tag>/app.js`.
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
/// `/v/<tag>/app.js` for `/app.js`. A file under it never changes, since
/// another page has another tag, and a script there names the scripts
/// beside it by the same tag.
#[must_use]
pub fn by_tag(at: &str) -> String {
    format!("{BY_TAG}{}{at}", page_tag())
}

/// The tag a file is asked for by, and the file's own path, of `path`:
/// `("0123456789abcdef", "/app.js")` of `/v/0123456789abcdef/app.js`.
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
        there.remove("/index.html");
        there.extend([PAGE.to_owned(), "/icon.svg".to_owned()]);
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
            if *at == PAGE || *at == WORKER {
                assert!(!named, "{at}: {page}");
            } else {
                assert!(named && !bare, "{at}: {page}");
            }
        }
    }

    #[test]
    fn the_scripts_the_page_does_not_name_are_loaded_ahead_as_modules() {
        let page = "<head><meta name=\"page-tag\" content=\"\">\n\
                    <script type=\"module\" src=\"/app.js\"></script>\n</head><body></body>";
        let served = versioned(page, "t");
        let (head, _) = served.split_once("</head>").unwrap();
        for (at, _, _) in FILES.iter().filter(|(_, kind, _)| *kind == SCRIPT) {
            let ahead = format!("<link rel=\"modulepreload\" href=\"{}\">", by_tag(at));
            let loaded = head.matches(&ahead).count();
            let expected = usize::from(*at != "/app.js" && *at != WORKER);
            assert_eq!(loaded, expected, "{at}: {served}");
        }
        assert!(served.contains(&format!("src=\"{}\"", by_tag("/app.js"))));
    }

    #[test]
    fn a_path_by_a_tag_reads_as_the_tag_and_the_files_path() {
        assert_eq!(tagged(&by_tag("/app.js")), Some((page_tag(), "/app.js")));
        assert_eq!(tagged("/v/old/a/b.js"), Some(("old", "/a/b.js")));
        assert_eq!(tagged("/v/old"), None);
        assert_eq!(tagged("/app.js"), None);
        assert_eq!(tagged("/events"), None);
        assert!(named_by_tag("/app.js").is_some());
        assert!(named_by_tag(PAGE).is_none());
        assert!(named_by_tag(WORKER).is_none());
        assert!(named_by_tag("/events").is_none());
    }

    #[test]
    fn a_script_names_a_file_beside_it_from_its_own_folder() {
        assert_eq!(beside("/app.js", "./pulse.js"), "/pulse.js");
        assert_eq!(beside("/a/b/d.js", "../c.js"), "/a/c.js");
        let holds = "import { a } from \"./a.js\";\nimport \"./b.js\";\n\
                     export { c } from \"../c.js\";\nimport {\n  d,\n} from \"./d.js\";\nconst from = \" from \\\"./no.js\\\"\";\n";
        assert_eq!(
            imports("/x/y.js", holds),
            ["/x/a.js", "/x/b.js", "/c.js", "/x/d.js"]
        );
    }
}
