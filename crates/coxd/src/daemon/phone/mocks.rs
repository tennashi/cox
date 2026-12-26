//! The folders an agent has coxd serve ([`Served`]), as the human asked
//! it to, on the Mac's own address, for the human to touch on the phone
//! an HTML page of the Mac's files that the stage shows the phone as a
//! picture alone: each at `/served/<name>/<path>`, until the agent stops
//! it, its chat is marked done, or coxd stops.
//!
//! coxd serves them on the port two after the page's, as a dev server
//! serves a web app, and the phone reaches them as it reaches any page
//! served on the Mac, through the relay (see [`super::relay`]), which
//! passes on what the human's phone alone sends: so a page served,
//! another origin than Cox's page, reads nothing of it, and does nothing
//! on it, since what the page posts has to say it comes from the page
//! itself (see [`super::from_the_page`]).
//!
//! What a folder served holds can be the project's code, so a request is
//! answered only as made to the Mac's own address, by its name, as a page
//! whose own name was turned to `127.0.0.1` does not make it.

use std::cell::RefCell;
use std::convert::Infallible;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::net::TcpListener;

use super::{Body, TEXT, answer, path_of};

/// The port the mocks are served on, for the page served on `page`: two
/// after it, the one after it being the relay's.
#[must_use]
pub fn port(page: u16) -> Option<u16> {
    page.checked_add(2)
}

/// What the address of a folder served starts with,
/// `/served/<name>/<path>`.
const SERVED: &str = "served";

/// A folder served to the phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Serving {
    /// What it is served as, `/served/<name>/`.
    pub name: String,
    /// The folder, as the file system resolves it.
    pub folder: PathBuf,
    /// The chat whose agent had it served, by its key.
    pub chat: u64,
}

/// The folders served to the phone, each for the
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

/// Where the folders are served, and which are.
#[derive(Clone, Debug)]
pub struct Mocks {
    /// The port of the Mac's own address they are served on.
    pub port: u16,
    pub served: Rc<Served>,
}

/// The biggest file served.
const MOST: u64 = 50 * 1024 * 1024;

/// The extension of `name`, in lowercase.
fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// The type of a file served, by its extension, as a browser takes it.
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

/// What a path of a folder served names.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    File(PathBuf),
    /// A folder named without the `/` that ends it, which the browser is
    /// sent to, so that the links of its `index.html` lead where they
    /// say.
    Folder,
}

/// The file that `path` names, `/served/<name>/<path>` of a folder of
/// `served`, a folder's `index.html` for the folder: none that is out of
/// the folder its start names, as through `..` or a link, nor hidden in
/// it, as its `.git`.
fn file(served: &Served, path: &str) -> Option<Found> {
    let path = cox_core::address::percent_decoded(path.trim_start_matches('/'));
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    if parts.next()? != SERVED {
        return None;
    }
    let name = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    if std::iter::once(name)
        .chain(rest.iter().copied())
        .any(|part| part.starts_with('.') || part.contains('\\'))
    {
        return None;
    }
    let folder = served.folder_of(name).filter(|folder| folder.is_dir())?;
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

/// The path the HTML page `page`, a file of the Mac or a folder with an
/// `index.html`, is served at, in a folder of `served`, of the chat
/// `chat` alone, if one is given. None for a file that is not served, as
/// one hidden, and for what is no HTML page.
#[must_use]
pub fn address(served: &Served, chat: Option<u64>, page: &Path) -> Option<String> {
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
    let servings = served.servings.borrow();
    servings
        .iter()
        .filter(|serving| chat.is_none_or(|chat| serving.chat == chat))
        .find_map(|serving| {
            let within: Vec<&str> = page
                .strip_prefix(&serving.folder)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_str())
                .collect::<Option<_>>()?;
            let path = path_of(
                [SERVED, serving.name.as_str()]
                    .into_iter()
                    .chain(within)
                    .chain(folder.then_some("")),
            );
            // Only where the page is what is answered there.
            (file(served, &path) == Some(Found::File(target.clone()))).then_some(path)
        })
}

/// Serves the folders of `mocks` on `listener`,
/// which listens on the port of `mocks`, of the Mac's own address.
pub async fn serve(listener: TcpListener, mocks: Mocks) {
    // The connections end with what serves them, as the page's do.
    let mut connections = tokio::task::JoinSet::new();
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::error!("a page could not come for a folder served: {error}");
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
                tracing::debug!("a connection to the folders served ended: {error}");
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
/// folder served it asks for.
fn told(request: &Request<Incoming>, mocks: &Mocks) -> Response<Body> {
    if request.method() != Method::GET {
        return answer(StatusCode::METHOD_NOT_ALLOWED, TEXT, "Only read");
    }
    if !on_the_mac(request.headers(), mocks.port) {
        return answer(
            StatusCode::MISDIRECTED_REQUEST,
            TEXT,
            "The folders are served at the Mac's own address alone.",
        );
    }
    let path = request.uri().path();
    let at = match file(&mocks.served, path) {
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
    // A page served runs what it holds, as the scripts it loads from elsewhere;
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
        let folder = a_page(&home);
        let folder = folder.canonicalize().unwrap();
        let served = Served::default();
        let file = |path: &str| file(&served, path);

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
        assert_eq!(
            file("/served/rep%6Frt/index.html"),
            Some(Found::File(folder.join("index.html")))
        );
        assert_eq!(file("/served/report"), Some(Found::Folder));
        #[cfg(unix)]
        std::os::unix::fs::symlink(folder.join(".git"), folder.join("git")).unwrap();
        for refused in [
            "/served",
            "/served/",
            "/served/index.html",
            "/served/other/index.html",
            "/served/report/.env",
            "/served/report/.git/config",
            "/served/report/git/config",
            "/served/report/../outside.html",
            "/served/report/%2E%2E/outside.html",
            "/served/report/out.html",
            "/report/index.html",
            "/outside.html",
        ] {
            assert_eq!(file(refused), None, "{refused}");
        }

        served.stop(1, None, None);
        assert_eq!(file("/served/report/index.html"), None, "stopped");
    }

    #[test]
    fn tells_where_a_page_is_served_only_where_it_is_answered() {
        let home = TempDir::new();
        let folder = a_page(&home);
        std::fs::create_dir_all(folder.join("a b")).unwrap();
        std::fs::write(folder.join("a b/index.html"), "<p>mock</p>").unwrap();
        let served = Served::default();
        let address = |chat, page: &Path| address(&served, chat, page);

        assert_eq!(address(None, &folder.join("index.html")), None);

        served.serve(1, &folder).unwrap();
        assert_eq!(
            address(None, &folder.join("index.html")).as_deref(),
            Some("/served/report/index.html")
        );
        assert_eq!(address(None, &folder).as_deref(), Some("/served/report/"));
        assert_eq!(
            address(None, &folder.join("a b")).as_deref(),
            Some("/served/report/a%20b/")
        );
        assert_eq!(
            address(None, &folder.join("assets/app.js")),
            None,
            "no page"
        );
        assert_eq!(address(Some(2), &folder.join("index.html")), None);
        assert_eq!(address(None, &home.join("outside.html")), None);
        #[cfg(unix)]
        assert_eq!(address(None, &folder.join("out.html")), None);

        served.stop(1, None, None);
        assert_eq!(address(None, &folder.join("index.html")), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn answers_a_folder_served_and_no_folder_of_an_older_cox_s_sketches() {
        use super::super::listen;
        use super::super::tests::ask;

        let home = TempDir::new();
        crate::storage::keep_on_this_thread(Some(home.join("data")));
        let sketch = crate::storage::path(crate::storage::Kept::Sketches)
            .unwrap()
            .join("scratch-1");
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
            // What an older Cox served by a sketch's name is served only
            // once an agent has its folder served.
            let mock = get("/scratch-1/").await;
            assert!(mock.starts_with("HTTP/1.1 404"), "{mock}");
            served.serve(2, &sketch).unwrap();
            let mock = get("/served/scratch-1/").await;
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
