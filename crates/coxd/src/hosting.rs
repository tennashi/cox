//! The pages Cox hosts: the files of one folder, `pages` in Cox's home,
//! at `http://127.0.0.1:<port>/<path>`, whether the phone's page is on or
//! not, for the stage to show them as a site: a page there loads its
//! scripts as modules and reads the files beside it, as one opened from a
//! file does not, and its address outlasts coxd. It serves that folder
//! alone, and knows of no chat, stage or phone.
//!
//! What the folder holds is the human's, so a request is answered only as
//! made to the Mac's own address, by its name, as a page whose own name
//! was turned to `127.0.0.1` does not make it; and only for a file that is
//! in the folder once the file system resolved it, not hidden there by a
//! name that starts with a dot (see [`found`]).

use std::convert::Infallible;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

/// The folder in the home whose files are hosted.
pub const PAGES: &str = "pages";

/// The port an installed Cox hosts them on, unless `settings.json` names
/// another: the one before the phone's page's.
pub const PORT: u16 = 7420;

/// How long coxd waits before it asks again for a port that was taken.
const RETRY: Duration = Duration::from_secs(5);

/// The biggest file hosted.
const MOST: u64 = 50 * 1024 * 1024;

const TEXT: &str = "text/plain; charset=utf-8";

/// The pages as this coxd hosts them, until it is let go.
pub struct Hosting {
    /// The folder, asked anew each time, as the human may move the home.
    root: Rc<dyn Fn() -> PathBuf>,
    /// The port that is listened on now: none while it is another's.
    port: watch::Receiver<Option<u16>>,
    task: Option<JoinHandle<()>>,
}

impl Drop for Hosting {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl Hosting {
    /// Hosts nothing: a daemon's before it serves, and a test's.
    #[must_use]
    pub fn none() -> Self {
        Self {
            root: Rc::new(PathBuf::new),
            port: watch::channel(None).1,
            task: None,
        }
    }

    /// Hosts the folder `root` answers on `port` of `127.0.0.1`, or, for
    /// 0, on one the system picks. A port that is taken is asked for
    /// again every few seconds: coxd runs without it meanwhile.
    #[must_use]
    pub fn start(port: u16, root: impl Fn() -> PathBuf + 'static) -> Self {
        Self::start_asking(port, root, RETRY)
    }

    fn start_asking(port: u16, root: impl Fn() -> PathBuf + 'static, every: Duration) -> Self {
        let root: Rc<dyn Fn() -> PathBuf> = Rc::new(root);
        let (at, listened) = watch::channel(None);
        let task = tokio::task::spawn_local(host(port, Rc::clone(&root), at, every));
        Self {
            root,
            port: listened,
            task: Some(task),
        }
    }

    /// The port the pages are hosted on now, if they are.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        *self.port.borrow()
    }

    /// Until it listens: the port it listens on.
    #[cfg(test)]
    pub(crate) async fn listening(&self) -> u16 {
        let mut port = self.port.clone();
        port.wait_for(Option::is_some).await.unwrap().unwrap()
    }

    /// The address of `page`, a file of the folder or a folder there with
    /// an `index.html`, with `after`, what follows its path, as a query:
    /// only one that is answered with that very file.
    ///
    /// # Errors
    ///
    /// In words for the agent: nothing is hosted now, as the port is
    /// taken; no file is there; or it is not in the folder, hidden in it,
    /// or a link out of it, with where to copy the page to.
    pub fn address(&self, page: &Path, after: &str) -> Result<String, String> {
        let Some(port) = self.port() else {
            return Err(
                "Cox hosts no pages now: another program has the port it hosts them on. The \
                 human frees that port, or names another as {\"pages\": {\"port\": ...}} in \
                 Cox's settings.json."
                    .to_owned(),
            );
        };
        let mut target = page
            .canonicalize()
            .map_err(|_| format!("there is no file at {}", page.display()))?;
        if target.is_dir() {
            target = target
                .join("index.html")
                .canonicalize()
                .map_err(|_| format!("the folder {} has no index.html to show", page.display()))?;
        }
        let folder = (self.root)();
        let outside = || {
            format!(
                "{page} is not in {folder}, the one folder Cox hosts pages from, or is hidden \
                 there by a name that starts with a dot, or is a link out of it. Copy it there \
                 with all it loads, to a folder of its own, as {folder}/<project>/<what it is>/, \
                 and show it from there.",
                page = page.display(),
                folder = folder.display()
            )
        };
        let root = folder.canonicalize().map_err(|_| outside())?;
        let parts = target
            .strip_prefix(&root)
            .map_err(|_| outside())?
            .components()
            .map(|part| part.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(outside)?;
        let mut path = String::new();
        for part in parts {
            path.push('/');
            path.push_str(&cox_core::address::percent_encoded(part));
        }
        if found(&root, &path) != Some(Found::File(target)) {
            return Err(outside());
        }
        Ok(format!("http://127.0.0.1:{port}{path}{after}"))
    }
}

/// Listens on `port`, once it is free, says in `at` which port that is,
/// and answers there with the files of the folder `root` answers.
async fn host(
    port: u16,
    root: Rc<dyn Fn() -> PathBuf>,
    at: watch::Sender<Option<u16>>,
    every: Duration,
) {
    let mut warned = false;
    let (listener, port) = loop {
        let bound = TcpListener::bind(("127.0.0.1", port)).await;
        match bound.and_then(|listener| Ok((listener.local_addr()?.port(), listener))) {
            Ok((port, listener)) => break (listener, port),
            Err(error) => {
                // The coxd before this one may still be going.
                if !std::mem::replace(&mut warned, true) {
                    tracing::warn!(port, "Cox hosts no pages until the port is free: {error}");
                }
                tokio::time::sleep(every).await;
            }
        }
    };
    let folder = root();
    if let Err(error) = std::fs::create_dir_all(&folder) {
        tracing::warn!("{} cannot be made: {error}", folder.display());
    }
    tracing::info!(port, folder = %folder.display(), "coxd hosts the pages");
    at.send_replace(Some(port));
    let mut connections = JoinSet::new();
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::error!("a request for a page hosted could not come: {error}");
                continue;
            }
        };
        while connections.try_join_next().is_some() {}
        let root = Rc::clone(&root);
        connections.spawn_local(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let root = root();
                async move { Ok::<_, Infallible>(answered(&request, port, root).await) }
            });
            if let Err(error) = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
            {
                tracing::debug!("a connection to the pages hosted ended: {error}");
            }
        });
    }
}

/// What a path of the folder names.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    File(PathBuf),
    /// A folder named without the `/` that ends it, which the browser is
    /// sent to, so that the links of its `index.html` lead where they
    /// say.
    Folder,
}

/// The one rule of what is hosted, for what answers and for
/// [`Hosting::address`]: the file `path` names in `root`, the folder as
/// the file system resolves it, a folder's `index.html` for the folder;
/// none that is out of it, as through `..` or a link, nor hidden in it,
/// as its `.git`.
fn found(root: &Path, path: &str) -> Option<Found> {
    let path = cox_core::address::percent_decoded(path.trim_start_matches('/'));
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if parts
        .iter()
        .any(|part| part.starts_with('.') || part.contains('\\'))
    {
        return None;
    }
    let shown = |at: &Path| {
        at.strip_prefix(root).is_ok_and(|within| {
            within.components().all(|part| match part {
                Component::Normal(part) => !part.to_string_lossy().starts_with('.'),
                _ => false,
            })
        })
    };
    let mut at = root.join(parts.join("/")).canonicalize().ok()?;
    if !shown(&at) {
        return None;
    }
    if at.is_dir() {
        if !(path.is_empty() || path.ends_with('/')) {
            return Some(Found::Folder);
        }
        at = at.join("index.html").canonicalize().ok()?;
    }
    (shown(&at) && at.is_file()).then_some(Found::File(at))
}

/// The type of a file hosted, by its extension, as a browser takes it.
fn kind(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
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

/// An answer of `status`, with `bytes` of the type `kind`.
fn answer(
    status: StatusCode,
    kind: &'static str,
    bytes: impl Into<Bytes>,
) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(bytes.into()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    // No page of another site reads a file of the folder as its own
    // picture or script.
    headers.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    response
}

/// What `request`, made to `port`, is told: the file of `root` it asks
/// for, read only.
async fn answered(request: &Request<Incoming>, port: u16, root: PathBuf) -> Response<Full<Bytes>> {
    if request.method() != Method::GET {
        return answer(StatusCode::METHOD_NOT_ALLOWED, TEXT, "Only read");
    }
    if !on_the_mac(request.headers(), port) {
        return answer(
            StatusCode::MISDIRECTED_REQUEST,
            TEXT,
            "The pages are hosted at the Mac's own address alone.",
        );
    }
    let path = request.uri().path().to_owned();
    let asked = path.clone();
    // The disk is slow, and what hosts shares the daemon's thread.
    let read = tokio::task::spawn_blocking(move || {
        let root = root.canonicalize().ok()?;
        Some(match found(&root, &asked)? {
            Found::Folder => None,
            Found::File(at) => {
                let bytes = std::fs::metadata(&at)
                    .ok()
                    .filter(|metadata| metadata.len() <= MOST)
                    .and_then(|_| std::fs::read(&at).ok())?;
                Some((kind(&at), bytes))
            }
        })
    })
    .await;
    match read {
        Ok(Some(Some((kind, bytes)))) => answer(StatusCode::OK, kind, bytes),
        Ok(Some(None)) => {
            let mut response = answer(StatusCode::MOVED_PERMANENTLY, TEXT, "");
            if let Ok(there) = HeaderValue::from_str(&format!("{path}/")) {
                response.headers_mut().insert(header::LOCATION, there);
            }
            response
        }
        _ => answer(StatusCode::NOT_FOUND, TEXT, "Not found"),
    }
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
        assert!(on_the_mac(&headers("localhost:7420"), 7420));
        assert!(on_the_mac(&headers("127.0.0.1:7420"), 7420));
        assert!(!on_the_mac(&headers("localhost:7421"), 7420));
        assert!(!on_the_mac(&headers("evil.example:7420"), 7420));
        assert!(!on_the_mac(&HeaderMap::new(), 7420));
    }

    /// The folder hosted, in `home`, with a page, a script beside it, a
    /// hidden file, and links out of it, and the file the links lead to.
    fn pages(home: &Path) -> PathBuf {
        let root = home.join(PAGES);
        let folder = root.join("report");
        std::fs::create_dir_all(folder.join("assets")).unwrap();
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join("index.html"), "<p>report</p>").unwrap();
        std::fs::write(folder.join("assets/app.js"), "run()").unwrap();
        std::fs::write(folder.join(".env"), "secret").unwrap();
        std::fs::write(folder.join(".git/config"), "secret").unwrap();
        std::fs::write(home.join("outside.html"), "secret").unwrap();
        std::fs::create_dir_all(home.join("elsewhere")).unwrap();
        std::fs::write(home.join("elsewhere/index.html"), "secret").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(home.join("outside.html"), folder.join("out.html")).unwrap();
            symlink(home.join("elsewhere"), folder.join("away")).unwrap();
            symlink(folder.join(".git"), folder.join("git")).unwrap();
        }
        root
    }

    #[test]
    fn finds_only_what_is_in_the_folder() {
        let home = TempDir::new();
        let root = pages(&home);
        let file = |path: &str| found(&root, path);

        assert_eq!(
            file("/report/"),
            Some(Found::File(root.join("report/index.html")))
        );
        assert_eq!(
            file("/report/assets/app.js"),
            Some(Found::File(root.join("report/assets/app.js")))
        );
        assert_eq!(
            file("/rep%6Frt/index.html"),
            Some(Found::File(root.join("report/index.html")))
        );
        assert_eq!(file("/report"), Some(Found::Folder));
        assert_eq!(file("/"), None, "the folder itself has no index.html");
        for refused in [
            "/other/index.html",
            "/report/.env",
            "/report/.git/config",
            "/report/git/config",
            "/report/../../outside.html",
            "/report/%2E%2E/%2E%2E/outside.html",
            "/report/out.html",
            "/report/away",
            "/report/away/",
            "/report/away/index.html",
            "/../outside.html",
            "/outside.html",
        ] {
            assert_eq!(file(refused), None, "{refused}");
        }

        std::fs::write(root.join("index.html"), "<p>all</p>").unwrap();
        assert_eq!(file("/"), Some(Found::File(root.join("index.html"))));
        assert_eq!(file(""), Some(Found::File(root.join("index.html"))));
    }

    /// What is answered to `method` for `path`, asked of `port` as `host`.
    async fn asked(port: u16, method: &str, path: &str, host: &str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let request =
            format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut told = Vec::new();
        stream.read_to_end(&mut told).await.unwrap();
        String::from_utf8_lossy(&told).into_owned()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn answers_the_files_of_the_folder_on_a_port_the_system_picks() {
        let home = TempDir::new();
        let root = pages(&home);
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let hosting = Hosting::start(0, {
                let root = root.clone();
                move || root.clone()
            });
            let port = hosting.listening().await;
            assert_ne!(port, 0);
            let here = format!("127.0.0.1:{port}");
            let get = |path: &'static str| asked(port, "GET", path, &here);

            let page = get("/report/").await;
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            assert!(page.contains("content-type: text/html"), "{page}");
            assert!(page.ends_with("<p>report</p>"), "{page}");
            let script = get("/report/assets/app.js").await;
            assert!(script.contains("content-type: text/javascript"), "{script}");
            assert!(script.ends_with("run()"), "{script}");
            let sent = get("/report").await;
            assert!(sent.starts_with("HTTP/1.1 301"), "{sent}");
            assert!(sent.contains("location: /report/\r\n"), "{sent}");
            let named = asked(port, "GET", "/report/", &format!("localhost:{port}")).await;
            assert!(named.starts_with("HTTP/1.1 200"), "{named}");

            for refused in [
                "/report/.env",
                "/report/.git/config",
                "/report/../../outside.html",
                "/report/%2E%2E/%2E%2E/outside.html",
                "/report/out.html",
                "/report/away/",
                "/other/",
            ] {
                let told = get(refused).await;
                assert!(told.starts_with("HTTP/1.1 404"), "{refused}: {told}");
                assert!(!told.contains("secret"), "{refused}: {told}");
            }
            let elsewhere = asked(port, "GET", "/report/", &format!("evil.example:{port}")).await;
            assert!(elsewhere.starts_with("HTTP/1.1 421"), "{elsewhere}");
            let written = asked(port, "POST", "/report/", &here).await;
            assert!(written.starts_with("HTTP/1.1 405"), "{written}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the pages are answered in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn makes_the_folder_and_takes_a_port_once_it_is_free() {
        let home = TempDir::new();
        let root = home.join(PAGES);
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let taken = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = taken.local_addr().unwrap().port();
            let hosting = Hosting::start_asking(
                port,
                {
                    let root = root.clone();
                    move || root.clone()
                },
                Duration::from_millis(10),
            );
            for _ in 0..8 {
                tokio::task::yield_now().await;
            }
            assert_eq!(hosting.port(), None);
            let refused = hosting.address(&root, "").unwrap_err();
            assert!(refused.contains("hosts no pages now"), "{refused}");

            drop(taken);
            assert_eq!(hosting.listening().await, port);
            assert!(root.is_dir(), "the folder is made");
            std::fs::write(root.join("index.html"), "<p>all</p>").unwrap();
            let page = asked(port, "GET", "/", &format!("127.0.0.1:{port}")).await;
            assert!(page.ends_with("<p>all</p>"), "{page}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the port is taken in time");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tells_the_address_of_a_page_only_where_it_is_answered() {
        let home = TempDir::new();
        let root = pages(&home);
        std::fs::create_dir_all(root.join("report/a b")).unwrap();
        std::fs::write(root.join("report/a b/index.html"), "<p>mock</p>").unwrap();
        let local = tokio::task::LocalSet::new();
        let test = local.run_until(async {
            let hosting = Hosting::start(0, {
                let root = root.clone();
                move || root.clone()
            });
            let port = hosting.listening().await;
            let at = |path: &str| format!("http://127.0.0.1:{port}{path}");

            let page = hosting.address(&root.join("report/index.html"), "?item=2#top");
            assert_eq!(page, Ok(at("/report/index.html?item=2#top")));
            assert_eq!(
                hosting.address(&root.join("report"), ""),
                Ok(at("/report/index.html")),
                "a folder is its index.html"
            );
            assert_eq!(
                hosting.address(&root.join("report/a b"), ""),
                Ok(at("/report/a%20b/index.html"))
            );
            let told = asked(
                port,
                "GET",
                "/report/a%20b/index.html",
                &format!("127.0.0.1:{port}"),
            )
            .await;
            assert!(told.ends_with("<p>mock</p>"), "{told}");

            let folder = root.display().to_string();
            for outside in [
                home.join("outside.html"),
                root.join("report/out.html"),
                root.join("report/.env"),
                root.join("report/git/config"),
                root.join("report/away"),
            ] {
                let refused = hosting.address(&outside, "").unwrap_err();
                assert!(refused.contains(&folder), "{refused}");
                assert!(refused.contains("Copy it there"), "{refused}");
            }
            let none = hosting.address(&root.join("none.html"), "").unwrap_err();
            assert!(none.contains("there is no file"), "{none}");
            let bare = hosting
                .address(&root.join("report/assets"), "")
                .unwrap_err();
            assert!(bare.contains("no index.html"), "{bare}");
        });
        tokio::time::timeout(Duration::from_secs(30), test)
            .await
            .expect("the addresses are told in time");
    }

    #[test]
    fn hosts_nothing_until_it_is_started() {
        let refused = Hosting::none().address(Path::new("/"), "").unwrap_err();
        assert!(refused.contains("hosts no pages now"), "{refused}");
    }
}
