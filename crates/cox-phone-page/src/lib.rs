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

/// The files the page names by the tag of what they hold, as
/// `/app.js?v=<tag>`: all it asks for by itself as it starts. Not the
/// page, which names them, nor the service worker, which the browser
/// asks for by its path alone: a phone asks for those two each time.
pub const VERSIONED: &[&str] = &[
    "/theme.css",
    "/app.css",
    "/habits.css",
    "/habits.js",
    "/bubbles.js",
    "/queue.js",
    "/pulse.js",
    "/fresh.js",
    "/app.js",
    "/icon.svg",
    "/manifest.webmanifest",
];

/// The tag of a file that holds `bytes`: the start of their SHA-256.
#[must_use]
pub fn tag_of(bytes: &[u8]) -> String {
    let sum = format!("{:x}", Sha256::digest(bytes));
    sum[..16].to_owned()
}

/// The tags of the [`FILES`], which never change while coxd runs.
#[must_use]
pub fn file_tags() -> &'static [(&'static str, String)] {
    static TAGS: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    TAGS.get_or_init(|| {
        FILES
            .iter()
            .map(|(at, _, text)| (*at, tag_of(text.as_bytes())))
            .collect()
    })
}

/// The tag of the page coxd serves: of every one of the [`FILES`], so
/// that it is another once any of them is. Not of the window's colors,
/// which a page reads again without being another page.
#[must_use]
pub fn page_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| {
        let mut files = String::new();
        for (at, tag) in file_tags() {
            files.push_str(at);
            files.push('=');
            files.push_str(tag);
            files.push('\n');
        }
        tag_of(files.as_bytes())
    })
}

/// Where the page's file says the page's own tag, and where it has none.
const UNTAGGED: &str = r#"<meta name="page-tag" content="">"#;

/// `page`, the page's file, saying its own tag (see [`page_tag`]), and
/// naming each of the [`VERSIONED`] files by the tag of what it holds
/// now: the window's colors, which change as the human changes them, by
/// `theme`, the tag of what they are now.
#[must_use]
pub fn versioned(page: &str, theme: &str) -> String {
    let tagged = format!(r#"<meta name="page-tag" content="{}">"#, page_tag());
    let mut page = page.replacen(UNTAGGED, &tagged, 1);
    for at in VERSIONED {
        let tag = if *at == "/theme.css" {
            theme
        } else {
            match file_tags().iter().find(|(file, _)| file == at) {
                Some((_, tag)) => tag.as_str(),
                None => continue,
            }
        };
        page = page.replace(&format!("\"{at}\""), &format!("\"{at}?v={tag}\""));
    }
    page
}

/// What the file at `at`, a path of the [`FILES`], holds.
#[must_use]
pub fn file(at: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(path, _, _)| *path == at)
        .map(|(_, _, holds)| *holds)
}
