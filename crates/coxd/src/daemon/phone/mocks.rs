//! The pages of the sketches, served on the Mac's own address for the
//! human to try a mock as it is, HTML and all, apart from Cox's own page.
//!
//! An agent makes a mock as a sketch from nothing, as plain HTML, for
//! the human to try what the work is to be before they agree on it. coxd
//! serves the sketches on the port two after the page's, as a dev server
//! serves a web app, and the phone reaches them as it reaches any page
//! served on the Mac, through the relay (see [`super::relay`]), which
//! passes on what the human's phone alone sends: so a mock, another
//! origin than Cox's page, reads nothing of it, and does nothing on it,
//! since what the page posts has to say it comes from the page itself
//! (see [`super::from_the_page`]).
//!
//! What a sketch's folder holds can be the project's code, so a request
//! is answered only as made to the Mac's own address, by its name, as a
//! page whose own name was turned to `127.0.0.1` does not make it.
//!
//! Beside the sketches, coxd serves here the folders an agent has it
//! serve ([`Served`]), as the human asked it to, for the human to touch
//! on the phone an HTML page of the Mac's files that the stage shows the
//! phone as a picture alone: each at `/served/<name>/<path>`, by the
//! rules a sketch is served by, until the agent stops it, its chat is
//! marked done, or coxd stops.

use std::cell::RefCell;
use std::convert::Infallible;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::net::TcpListener;

use super::{Body, TEXT, answer, path_of};
use crate::storage::{self, Kept};

/// The port the mocks are served on, for the page served on `page`: two
/// after it, the one after it being the relay's.
#[must_use]
pub fn port(page: u16) -> Option<u16> {
    page.checked_add(2)
}

/// The folder the sketches keep what they discarded in, which is no
/// sketch's.
const DISCARDED: &str = "discarded";

/// What the address of a folder served beside the sketches starts with,
/// `/served/<name>/<path>`: no sketch's name, as Cox names a sketch's
/// folder `<name>-<number>`, and a folder of this name among the
/// sketches is taken for none.
const SERVED: &str = "served";

/// A folder served to the phone beside the sketches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Serving {
    /// What it is served as, `/served/<name>/`.
    pub name: String,
    /// The folder, as the file system resolves it.
    pub folder: PathBuf,
    /// The chat whose agent had it served, by its key.
    pub chat: u64,
}

/// The folders served to the phone beside the sketches, each for the
/// chat whose agent had it served. Kept in memory alone, so that none is
/// served past the coxd that was asked for it.
#[derive(Debug, Default)]
pub struct Served {
    servings: RefCell<Vec<Serving>>,
}

impl Served {
    /// Serves `folder` for the chat `chat`, and answers the name it is
    /// served as: the one it has, when the chat serves it already.
    ///
    /// # Errors
    ///
    /// When `folder` is no folder, or is the human's home or a folder
    /// above it, which holds more than a page's files.
    pub fn serve(&self, chat: u64, folder: &Path) -> Result<String, String> {
        let folder = folder
            .canonicalize()
            .ok()
            .filter(|folder| folder.is_dir())
            .ok_or_else(|| format!("{} is no folder", folder.display()))?;
        if std::env::home_dir()
            .is_some_and(|home| home.canonicalize().unwrap_or(home).starts_with(&folder))
        {
            return Err(format!(
                "{} holds the human's whole home: serve the folder the page's files are in",
                folder.display()
            ));
        }
        let mut servings = self.servings.borrow_mut();
        if let Some(serving) = servings
            .iter()
            .find(|serving| serving.chat == chat && serving.folder == folder)
        {
            return Ok(serving.name.clone());
        }
        let called: String = folder
            .file_name()
            .map_or_default(|name| name.to_string_lossy())
            .chars()
            .map(|letter| match letter {
                letter if letter.is_alphanumeric() || letter == '_' => letter,
                _ => '-',
            })
            .collect();
        let called = match called.trim_matches('-') {
            "" => "page",
            called => called,
        };
        let name = (1..=u32::MAX)
            .map(|number| match number {
                1 => called.to_owned(),
                _ => format!("{called}-{number}"),
            })
            .find(|name| servings.iter().all(|serving| serving.name != *name))
            .ok_or("there is no name left to serve it as")?;
        servings.push(Serving {
            name: name.clone(),
            folder,
            chat,
        });
        Ok(name)
    }

    /// Stops serving what the chat `chat` serves as `named`, or at
    /// `at`, a folder served or a file in one; all the chat serves, when
    /// neither is given. Answers what it stopped: nothing, for what was
    /// not served.
    pub fn stop(&self, chat: u64, named: Option<&str>, at: Option<&Path>) -> Vec<Serving> {
        let all = named.is_none() && at.is_none();
        let mut stopped = Vec::new();
        self.servings.borrow_mut().retain(|serving| {
            let stops = serving.chat == chat && (all || serving.is(named, at));
            if stops {
                stopped.push(serving.clone());
            }
            !stops
        });
        stopped
    }

    /// What any chat serves as `named` or at `at`.
    #[must_use]
    pub fn found(&self, named: Option<&str>, at: Option<&Path>) -> Vec<Serving> {
        self.servings
            .borrow()
            .iter()
            .filter(|serving| serving.is(named, at))
            .cloned()
            .collect()
    }

    /// What the chat `chat` serves.
    #[must_use]
    pub fn of(&self, chat: u64) -> Vec<Serving> {
        self.servings
            .borrow()
            .iter()
            .filter(|serving| serving.chat == chat)
            .cloned()
            .collect()
    }

    /// The folder served as `name`.
    fn folder_of(&self, name: &str) -> Option<PathBuf> {
        self.servings
            .borrow()
            .iter()
            .find(|serving| serving.name == name)
            .map(|serving| serving.folder.clone())
    }
}

impl Serving {
    /// Whether it is served as `named`, or its folder is `at` or holds
    /// the file `at`.
    fn is(&self, named: Option<&str>, at: Option<&Path>) -> bool {
        named == Some(self.name.as_str())
            || at.is_some_and(|at| {
                // What is there no more is still what was served.
                let at = at.canonicalize().unwrap_or_else(|_| at.to_owned());
                at == self.folder || (at.is_file() && at.starts_with(&self.folder))
            })
    }
}

/// Where the mocks are served, and what is served there beside the
/// sketches.
#[derive(Clone, Debug)]
pub struct Mocks {
    /// The port of the Mac's own address they are served on.
    pub port: u16,
    pub served: Rc<Served>,
}

/// How many pages of a sketch the phone lists, at most.
const PAGES: usize = 40;

/// How deep in a sketch's folder its pages are looked for.
const DEEP: usize = 4;

/// The biggest file of a sketch served.
const MOST: u64 = 50 * 1024 * 1024;

/// The folders a sketch's pages are not looked for in, beside those
/// whose name starts with a dot.
const NOT_LOOKED_IN: &[&str] = &["node_modules", "target"];

/// The name of the sketch whose folder is `folder` and the paths of its
/// HTML pages there, the shallowest first, an `index.html` first of
/// those in a folder, unless `folder` is no sketch's, in `sketches`.
#[must_use]
pub fn pages(sketches: &Path, folder: &Path) -> Option<(String, Vec<String>)> {
    let sketches = sketches.canonicalize().ok()?;
    let folder = folder.canonicalize().ok()?;
    if folder.parent()? != sketches {
        return None;
    }
    let name = folder.file_name()?.to_str()?.to_owned();
    if name == DISCARDED || name == SERVED || name.starts_with('.') {
        return None;
    }
    let mut pages = Vec::new();
    find(&folder, "", 0, &mut pages);
    pages.sort_by_key(|page: &String| {
        let index = page == "index.html" || page.ends_with("/index.html");
        (page.matches('/').count(), !index, page.clone())
    });
    pages.truncate(PAGES);
    Some((name, pages))
}

/// Adds the pages in `at` of `folder`, `deep` folders down, to `pages`.
fn find(folder: &Path, at: &str, deep: usize, pages: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder.join(at)) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}/{name}")
        };
        if kind.is_dir() && deep < DEEP && !NOT_LOOKED_IN.contains(&name.as_str()) {
            find(folder, &path, deep + 1, pages);
        } else if kind.is_file() && matches!(extension(&name).as_deref(), Some("html" | "htm")) {
            pages.push(path);
        }
    }
}

/// The extension of `name`, in lowercase.
fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// The type of a file of a sketch, by its extension, as a browser takes
/// it.
fn kind(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    match extension(name).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("wasm") => "application/wasm",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("txt" | "md") => TEXT,
        _ => "application/octet-stream",
    }
}

/// What a path of a sketch, or of a folder served, names.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    File(PathBuf),
    /// A folder named without the `/` that ends it, which the browser is
    /// sent to, so that the links of its `index.html` lead where they
    /// say.
    Folder,
}

/// The file that `path` names, `/<sketch>/<path>` of a sketch in
/// `sketches`, or `/served/<name>/<path>` of a folder of `served`, a
/// folder's `index.html` for the folder: none that is out of the folder
/// its start names, as through `..` or a link, nor hidden in it, as its
/// `.git`.
fn file(sketches: Option<&Path>, served: &Served, path: &str) -> Option<Found> {
    let path = cox_core::address::percent_decoded(path.trim_start_matches('/'));
    let mut parts = path.split('/');
    let first = parts.next()?;
    let mut rest: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    if first.is_empty()
        || std::iter::once(first)
            .chain(rest.iter().copied())
            .any(|part| part.starts_with('.') || part.contains('\\'))
    {
        return None;
    }
    let folder = if first == SERVED {
        if rest.is_empty() {
            return None;
        }
        served
            .folder_of(rest.remove(0))
            .filter(|folder| folder.is_dir())?
    } else {
        sketch(sketches?, first)?
    };
    let mut at = folder.join(rest.join("/")).canonicalize().ok()?;
    if at.is_dir() {
        if !path.ends_with('/') {
            return Some(Found::Folder);
        }
        at = at.join("index.html").canonicalize().ok()?;
    }
    let within = at.strip_prefix(&folder).ok()?;
    let hidden = within.components().any(|part| match part {
        Component::Normal(part) => part.to_string_lossy().starts_with('.'),
        _ => true,
    });
    (!hidden && at.is_file()).then_some(Found::File(at))
}

/// The folder of the sketch named `name` in `sketches`.
fn sketch(sketches: &Path, name: &str) -> Option<PathBuf> {
    if name == DISCARDED {
        return None;
    }
    let sketches = sketches.canonicalize().ok()?;
    let sketch = sketches.join(name).canonicalize().ok()?;
    // A sketch is a folder: a file beside the sketches is none of theirs,
    // though macOS finds `<file>/` as the file itself.
    (sketch.parent()? == sketches && sketch.is_dir()).then_some(sketch)
}

/// The path the HTML page `page`, a file of the Mac or a folder with an
/// `index.html`, is served at: in its sketch in `sketches`, if it is in
/// one, or else in a folder of `served`, of the chat `chat` alone, if
/// one is given. None for a file that is not served, as one hidden, and
/// for what is no HTML page.
#[must_use]
pub fn address(
    sketches: Option<&Path>,
    served: &Served,
    chat: Option<u64>,
    page: &Path,
) -> Option<String> {
    let page = page.canonicalize().ok()?;
    let (target, folder) = if page.is_dir() {
        (page.join("index.html").canonicalize().ok()?, true)
    } else {
        (page.clone(), false)
    };
    let name = target.file_name()?.to_str()?;
    if !matches!(extension(name).as_deref(), Some("html" | "htm")) {
        return None;
    }
    let in_sketch = sketches
        .and_then(|sketches| sketches.canonicalize().ok())
        .and_then(|sketches| Some((None, page.strip_prefix(sketches).ok()?.to_owned())));
    let in_served = served
        .servings
        .borrow()
        .iter()
        .filter(|serving| chat.is_none_or(|chat| serving.chat == chat))
        .filter_map(|serving| {
            let within = page.strip_prefix(&serving.folder).ok()?;
            Some((Some(serving.name.clone()), within.to_owned()))
        })
        .collect::<Vec<_>>();
    in_sketch
        .into_iter()
        .chain(in_served)
        .find_map(|(serving, within)| {
            let within: Vec<&str> = within
                .components()
                .map(|part| part.as_os_str().to_str())
                .collect::<Option<_>>()?;
            let start = serving.as_deref().map(|name| [SERVED, name]);
            let path = path_of(
                start
                    .iter()
                    .flatten()
                    .copied()
                    .chain(within)
                    .chain(folder.then_some("")),
            );
            // Only where the page is what is answered there.
            (file(sketches, served, &path) == Some(Found::File(target.clone()))).then_some(path)
        })
}

/// Serves the sketches' pages, and the folders of `mocks`, on `listener`,
/// which listens on the port of `mocks`, of the Mac's own address.
pub async fn serve(listener: TcpListener, mocks: Mocks) {
    // The connections end with what serves them, as the page's do.
    let mut connections = tokio::task::JoinSet::new();
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::error!("a page could not come for a sketch: {error}");
                continue;
            }
        };
        while connections.try_join_next().is_some() {}
        let mocks = mocks.clone();
        connections.spawn_local(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let told = told(&request, &mocks);
                async move { Ok::<_, Infallible>(told) }
            });
            if let Err(error) = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
            {
                tracing::debug!("a connection to the sketches ended: {error}");
            }
        });
    }
}

/// Whether a request with `headers` was made to `port` of the Mac's own
/// address, by its name.
fn on_the_mac(headers: &HeaderMap, port: u16) -> bool {
    headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .is_some_and(|host| {
            host == format!("localhost:{port}") || host == format!("127.0.0.1:{port}")
        })
}

/// What `request`, made to the port of `mocks`, is told: the file of a
/// sketch, or of a folder served, it asks for.
fn told(request: &Request<Incoming>, mocks: &Mocks) -> Response<Body> {
    if request.method() != Method::GET {
        return answer(StatusCode::METHOD_NOT_ALLOWED, TEXT, "Only read");
    }
    if !on_the_mac(request.headers(), mocks.port) {
        return answer(
            StatusCode::MISDIRECTED_REQUEST,
            TEXT,
            "The sketches are served at the Mac's own address alone.",
        );
    }
    let path = request.uri().path();
    let sketches = storage::path(Kept::Sketches);
    let at = match file(sketches.as_deref(), &mocks.served, path) {
        Some(Found::File(at)) => at,
        Some(Found::Folder) => {
            let mut response = answer(StatusCode::MOVED_PERMANENTLY, TEXT, "");
            if let Ok(there) = HeaderValue::from_str(&format!("{path}/")) {
                response.headers_mut().insert(header::LOCATION, there);
            }
            return response;
        }
        None => return answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
    };
    let read = std::fs::metadata(&at)
        .ok()
        .filter(|metadata| metadata.len() <= MOST)
        .and_then(|_| std::fs::read(&at).ok());
    let Some(bytes) = read else {
        return answer(StatusCode::NOT_FOUND, TEXT, "Not found");
    };
    let mut response = answer(StatusCode::OK, kind(&at), bytes);
    // A mock runs what it holds, as the scripts it loads from elsewhere;
    // the relay says who may frame it.
    response
        .headers_mut()
        .remove(header::CONTENT_SECURITY_POLICY);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn lists_the_pages_of_a_sketch_alone() {
        let sketches = TempDir::new();
        let sketch = sketches.join("scratch-1");
        for file in [
            "about.html",
            "index.html",
            "shop/index.html",
            "shop/cart.HTM",
            "style.css",
            ".git/info.html",
            "node_modules/x/index.html",
        ] {
            let path = sketch.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "<p>hi</p>").unwrap();
        }

        let (name, found) = pages(&sketches, &sketch).unwrap();

        assert_eq!(name, "scratch-1");
        assert_eq!(
            found,
            [
                "index.html",
                "about.html",
                "shop/index.html",
                "shop/cart.HTM"
            ]
        );
        assert_eq!(pages(&sketches, &sketches), None);
        assert_eq!(pages(&sketches, &sketch.join("shop")), None);
        std::fs::create_dir_all(sketches.join(DISCARDED)).unwrap();
        assert_eq!(pages(&sketches, &sketches.join(DISCARDED)), None);
    }

    #[test]
    fn serves_only_what_is_in_a_sketch() {
        let sketches = TempDir::new();
        let sketch = sketches.join("scratch-2");
        std::fs::create_dir_all(sketch.join(".git")).unwrap();
        std::fs::create_dir_all(sketch.join("app")).unwrap();
        std::fs::write(sketch.join("index.html"), "<p>mock</p>").unwrap();
        std::fs::write(sketch.join("app/index.html"), "<p>app</p>").unwrap();
        std::fs::write(sketch.join(".git/config"), "secret").unwrap();
        std::fs::write(sketches.join("outside.html"), "no").unwrap();
        let none = Served::default();
        let file = |path: &str| file(Some(&sketches), &none, path);

        assert_eq!(
            file("/scratch-2/"),
            Some(Found::File(sketch.join("index.html")))
        );
        assert_eq!(
            file("/scratch-2/app/"),
            Some(Found::File(sketch.join("app/index.html")))
        );
        assert_eq!(file("/scratch-2/app"), Some(Found::Folder));
        assert_eq!(
            file("/scratch%2D2/index.html"),
            Some(Found::File(sketch.join("index.html")))
        );
        assert_eq!(file("/scratch-2/.git/config"), None);
        assert_eq!(file("/scratch-2/../outside.html"), None);
        assert_eq!(file("/scratch-2/%2E%2E/outside.html"), None);
        assert_eq!(file("/outside.html"), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(sketches.join("outside.html"), sketch.join("out.html"))
                .unwrap();
            std::os::unix::fs::symlink(sketch.join(".git"), sketch.join("git")).unwrap();
            assert_eq!(file("/scratch-2/out.html"), None);
            assert_eq!(file("/scratch-2/git/config"), None);
        }
    }

    #[test]
    fn answers_only_as_made_to_the_macs_own_address() {
        let headers = |host: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, host.parse().unwrap());
            headers
        };
        assert!(on_the_mac(&headers("localhost:7423"), 7423));
        assert!(on_the_mac(&headers("127.0.0.1:7423"), 7423));
        assert!(!on_the_mac(&headers("localhost:7424"), 7423));
        assert!(!on_the_mac(&headers("evil.example:7423"), 7423));
        assert!(!on_the_mac(&HeaderMap::new(), 7423));
    }

    /// A folder with a page, a script beside it, a hidden file, and links
    /// out of it, and the file the links lead to.
    fn a_page(home: &Path) -> PathBuf {
        let folder = home.join("report");
        std::fs::create_dir_all(folder.join("assets")).unwrap();
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join("index.html"), "<p>report</p>").unwrap();
        std::fs::write(folder.join("assets/app.js"), "run()").unwrap();
        std::fs::write(folder.join(".env"), "secret").unwrap();
        std::fs::write(folder.join(".git/config"), "secret").unwrap();
        std::fs::write(home.join("outside.html"), "secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join("outside.html"), folder.join("out.html")).unwrap();
        folder
    }

    #[test]
    fn serves_a_folder_once_for_a_chat_until_the_chat_stops_it() {
        let home = TempDir::new();
        let folder = a_page(&home);
        let other = home.join("other");
        std::fs::create_dir(&other).unwrap();
        let served = Served::default();

        let name = served.serve(1, &folder).unwrap();
        assert_eq!(name, "report");
        assert_eq!(served.serve(1, &folder).unwrap(), name, "the same again");
        assert_eq!(served.serve(1, &folder.join("assets/..")).unwrap(), name);
        assert_eq!(served.of(1).len(), 1);
        // Another chat serves it as its own, and another folder is
        // another serving.
        assert_eq!(served.serve(2, &folder).unwrap(), "report-2");
        assert_eq!(served.serve(1, &other).unwrap(), "other");

        // By the folder, by a file in it, and by the name; again is
        // nothing.
        assert_eq!(served.stop(1, None, Some(&folder)).len(), 1);
        assert_eq!(served.stop(1, None, Some(&folder)), []);
        assert_eq!(served.serve(1, &folder).unwrap(), "report", "served anew");
        assert_eq!(
            served.stop(1, None, Some(&folder.join("index.html"))).len(),
            1
        );
        assert_eq!(served.serve(1, &folder).unwrap(), "report");
        assert!(served.stop(2, Some("report"), None).is_empty(), "not its");
        assert_eq!(served.stop(1, Some("report"), None).len(), 1);

        // All of a chat's leaves another chat's.
        served.serve(1, &folder).unwrap();
        let stopped = served.stop(1, None, None);
        assert_eq!(stopped.len(), 2);
        assert_eq!(served.of(1), []);
        assert_eq!(served.of(2)[0].name, "report-2");
        assert_eq!(served.found(None, Some(&folder)), served.of(2));

        // What holds more than a page's files is not served.
        assert!(served.serve(1, &folder.join("index.html")).is_err());
        assert!(served.serve(1, &home.join("none")).is_err());
        assert!(served.serve(1, Path::new("/")).is_err());
        if let Some(home) = std::env::home_dir() {
            assert!(served.serve(1, &home).is_err());
        }
    }

    #[test]
    fn serves_only_what_is_in_a_folder_served() {
        let home = TempDir::new();
        let sketches = home.join("sketches");
        // A folder of the name the served go by, among the sketches, is no
        // sketch.
        std::fs::create_dir_all(sketches.join(SERVED)).unwrap();
        std::fs::write(sketches.join(SERVED).join("index.html"), "no").unwrap();
        let folder = a_page(&home);
        let folder = folder.canonicalize().unwrap();
        let served = Served::default();
        let file = |path: &str| file(Some(&sketches), &served, path);

        assert_eq!(file("/served/report/index.html"), None, "not served yet");
        served.serve(1, &folder).unwrap();
        assert_eq!(
            file("/served/report/"),
            Some(Found::File(folder.join("index.html")))
        );
        assert_eq!(
            file("/served/report/assets/app.js"),
            Some(Found::File(folder.join("assets/app.js")))
        );
        assert_eq!(file("/served/report"), Some(Found::Folder));
        for refused in [
            "/served",
            "/served/",
            "/served/index.html",
            "/served/other/index.html",
            "/served/report/.env",
            "/served/report/.git/config",
            "/served/report/../outside.html",
            "/served/report/%2E%2E/outside.html",
            "/served/report/out.html",
            "/report/index.html",
        ] {
            assert_eq!(file(refused), None, "{refused}");
        }
        assert_eq!(pages(&sketches, &sketches.join(SERVED)), None);

        served.stop(1, None, None);
        assert_eq!(file("/served/report/index.html"), None, "stopped");
    }

    #[test]
    fn tells_where_a_page_is_served_only_where_it_is_answered() {
        let home = TempDir::new();
        let sketches = home.join("sketches");
        let sketch = sketches.join("scratch-1");
        std::fs::create_dir_all(sketch.join("a b")).unwrap();
        std::fs::write(sketch.join("a b/index.html"), "<p>mock</p>").unwrap();
        std::fs::write(sketch.join("style.css"), "p {}").unwrap();
        let folder = a_page(&home);
        let served = Served::default();
        let address = |chat, page: &Path| address(Some(&sketches), &served, chat, page);

        // In a sketch, with nothing served.
        assert_eq!(
            address(None, &sketch.join("a b/index.html")).as_deref(),
            Some("/scratch-1/a%20b/index.html")
        );
        assert_eq!(
            address(None, &sketch.join("a b")).as_deref(),
            Some("/scratch-1/a%20b/")
        );
        assert_eq!(address(None, &sketch.join("style.css")), None, "no page");
        assert_eq!(address(None, &folder.join("index.html")), None);

        served.serve(1, &folder).unwrap();
        assert_eq!(
            address(None, &folder.join("index.html")).as_deref(),
            Some("/served/report/index.html")
        );
        assert_eq!(address(None, &folder).as_deref(), Some("/served/report/"));
        assert_eq!(address(Some(2), &folder.join("index.html")), None);
        assert_eq!(address(None, &home.join("outside.html")), None);
        #[cfg(unix)]
        assert_eq!(address(None, &folder.join("out.html")), None);

        served.stop(1, None, None);
        assert_eq!(address(None, &folder.join("index.html")), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn answers_a_folder_served_as_it_answers_a_sketch() {
        use super::super::listen;
        use super::super::tests::ask;

        let home = TempDir::new();
        crate::storage::keep_on_this_thread(Some(home.join("data")));
        let sketch = storage::path(Kept::Sketches).unwrap().join("scratch-1");
        std::fs::create_dir_all(&sketch).unwrap();
        std::fs::write(sketch.join("index.html"), "<p>mock</p>").unwrap();
        let folder = a_page(&home);
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let listener = listen(0).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let served = Rc::new(Served::default());
            let mocks = Mocks {
                port,
                served: Rc::clone(&served),
            };
            tokio::task::spawn_local(serve(listener, mocks));
            let asked = |method: &str, path: &str, host: String| {
                let request = format!(
                    "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
                );
                async move { ask(port, request, "").await }
            };
            let here = format!("localhost:{port}");
            let get = |path: &'static str| asked("GET", path, here.clone());

            assert!(get("/served/report/").await.starts_with("HTTP/1.1 404"));
            served.serve(1, &folder).unwrap();
            let page = get("/served/report/").await;
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            assert!(page.contains("content-type: text/html"), "{page}");
            assert!(page.ends_with("<p>report</p>"), "{page}");
            let script = get("/served/report/assets/app.js").await;
            assert!(script.contains("content-type: text/javascript"), "{script}");
            assert!(script.ends_with("run()"), "{script}");
            let sent = get("/served/report").await;
            assert!(sent.starts_with("HTTP/1.1 301"), "{sent}");
            assert!(sent.contains("location: /served/report/"), "{sent}");
            let mock = get("/scratch-1/").await;
            assert!(mock.ends_with("<p>mock</p>"), "{mock}");

            for refused in [
                "/served/report/.env",
                "/served/report/../outside.html",
                "/served/report/out.html",
                "/served/other/",
            ] {
                let told = get(refused).await;
                assert!(told.starts_with("HTTP/1.1 404"), "{refused}: {told}");
                assert!(!told.contains("secret"), "{refused}: {told}");
            }
            let elsewhere = asked("GET", "/served/report/", format!("evil.example:{port}")).await;
            assert!(elsewhere.starts_with("HTTP/1.1 421"), "{elsewhere}");
            let written = asked("POST", "/served/report/", here.clone()).await;
            assert!(written.starts_with("HTTP/1.1 405"), "{written}");

            served.stop(1, None, None);
            assert!(get("/served/report/").await.starts_with("HTTP/1.1 404"));
        });
        tokio::time::timeout(std::time::Duration::from_secs(30), test)
            .await
            .expect("the mocks answer in time");
    }
}
