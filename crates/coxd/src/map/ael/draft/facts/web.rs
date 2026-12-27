//! The web pages a package serves: a folder inside a package of another
//! kind that holds a page and the scripts a browser runs on it, as the
//! page a daemon serves to a phone. Whether a browser of its own or a
//! web view of the program loads one is in no file, but a web app
//! manifest says the page is installed as an app of its own.

use super::{Package, Program, ProgramKind, Tree, base, ends, folder, known, within};

/// The page a folder is entered by.
const PAGE: &str = "index.html";

/// The extension of a web app manifest.
const MANIFEST: &str = "webmanifest";

/// The extensions of the source a browser runs.
const SCRIPTS: [&str; 6] = ["js", "jsx", "ts", "tsx", "mjs", "cjs"];

/// Whether a browser runs the source file `path`, and no server does:
/// it is written in a language of the web.
pub(crate) fn script(path: &str) -> bool {
    SCRIPTS.iter().any(|extension| ends(path, extension))
}

/// The pages the packages `packages` of `tree` serve, each a program a
/// browser loads: a folder under a package's own that holds an
/// `index.html` and, in it or under it, a script of `sources`, with
/// nothing on its path or its package that says to leave it out. A
/// package that is a browser app itself, by `programs`, has none, and
/// a page under another is part of that one.
pub(super) fn served(
    tree: &Tree<'_>,
    packages: &[Package],
    programs: &[Program],
    sources: &[String],
) -> Vec<Program> {
    let holder = |dir: &str| {
        let holding = packages.iter().filter(|package| {
            within(&package.dir, dir) && package.dir != dir && !package.dir.is_empty()
                || package.dir.is_empty() && !dir.is_empty()
        });
        holding.max_by_key(|package| package.dir.len())
    };
    let browser = |package: &Package| {
        let of = programs.iter().filter(|one| one.package == package.dir);
        of.into_iter()
            .any(|one| one.kind == ProgramKind::BrowserApp)
    };
    let mut served: Vec<Program> = Vec::new();
    let mut pages: Vec<&str> = tree.named(PAGE).collect();
    pages.sort_unstable();
    for page in pages {
        let dir = folder(page);
        let Some(package) = holder(dir) else {
            continue;
        };
        let scripted = (sources.iter()).any(|file| within(dir, file) && script(file));
        let own = packages.iter().any(|package| package.dir == dir);
        let inner = served.iter().any(|outer| within(&outer.key, dir));
        let hinted = !known::hints(dir, base(dir)).is_empty() || !package.hints.is_empty();
        if !scripted || own || inner || hinted || browser(package) {
            continue;
        }
        served.push(Program {
            key: dir.to_owned(),
            package: package.dir.clone(),
            name: base(dir).to_owned(),
            entry: page.to_owned(),
            kind: ProgramKind::BrowserApp,
            hints: Vec::new(),
            served: true,
            installed: tree.under(dir).any(|file| ends(file, MANIFEST)),
        });
    }
    served
}
