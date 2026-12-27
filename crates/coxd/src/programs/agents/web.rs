//! What Cox fetches over HTTP to start an agent or a language server:
//! the registry, a release as GitHub lists it, and the archive of a
//! program. Each has a time to arrive within and a size it may not pass
//! (see [`Patience`]), so that a server that stops answering, or one that
//! sends without end, fails the fetch, which a chat waits on, and another
//! chat behind it (see [`super::download`]), instead of holding them for
//! good.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;
use std::time::Duration;

use anyhow::Context as _;

/// How long a server has to give what Cox fetches of it, and how much of
/// it there may be.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// How long it has to take the connection.
    connects_within: Duration,
    /// How long it has, once asked, to start answering.
    answers_within: Duration,
    /// How long all of it has to arrive, from the start.
    arrives_within: Duration,
    /// How many bytes it may be.
    at_most: u64,
}

/// For a list Cox reads whole, as the registry, or a release of GitHub's.
pub const LIST: Patience = Patience {
    connects_within: Duration::from_secs(30),
    answers_within: Duration::from_secs(30),
    arrives_within: Duration::from_mins(1),
    at_most: 10 << 20,
};

/// For the archive of a program, which a slow line takes long to carry.
pub const ARCHIVE: Patience = Patience {
    connects_within: Duration::from_secs(30),
    answers_within: Duration::from_mins(1),
    arrives_within: Duration::from_mins(30),
    at_most: 2 << 30,
};

/// Asks for `url`, with `headers`, as `patience` allows.
fn asked(
    url: &str,
    headers: &[(&str, &str)],
    patience: Patience,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let mut request = ureq::get(url)
        .config()
        .timeout_connect(Some(patience.connects_within))
        .timeout_recv_response(Some(patience.answers_within))
        .timeout_global(Some(patience.arrives_within))
        .build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.call()
}

/// What `url` answers, sent `headers`, as text.
///
/// # Errors
///
/// When the server cannot be reached, answers an error, or does not
/// answer as `patience` allows.
pub fn text(url: &str, headers: &[(&str, &str)], patience: Patience) -> anyhow::Result<String> {
    let read = || {
        asked(url, headers, patience)?
            .body_mut()
            .with_config()
            .limit(patience.at_most)
            .read_to_string()
    };
    read().with_context(|| format!("fetching {url}"))
}

/// Downloads `url` to the file at `to`.
///
/// # Errors
///
/// When the server cannot be reached, answers an error, or does not
/// answer as `patience` allows, or the file cannot be written.
pub fn file(url: &str, to: &Path, patience: Patience) -> anyhow::Result<()> {
    let download = || -> anyhow::Result<()> {
        let mut response = asked(url, &[], patience)?;
        let mut file = File::create(to)?;
        let mut body = response
            .body_mut()
            .with_config()
            .limit(patience.at_most)
            .reader();
        io::copy(&mut body, &mut file)?;
        file.flush()?;
        Ok(())
    };
    download().with_context(|| format!("downloading {url}"))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::*;
    use crate::testing::TempDir;

    /// A server on a port of its own that answers each request with what
    /// `answer` writes, then holds the connection open until the `Sender`
    /// is dropped.
    fn serve(answer: impl Fn(&mut TcpStream) + Send + 'static) -> (String, Sender<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/agent.tar.gz", listener.local_addr().unwrap());
        let (open, closed): (Sender<()>, Receiver<()>) = channel();
        std::thread::spawn(move || {
            let streams: Vec<TcpStream> = listener
                .incoming()
                .map_while(Result::ok)
                .map(|mut stream| {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                        line.clear();
                    }
                    answer(&mut stream);
                    stream
                })
                .take(1)
                .collect();
            let _ = closed.recv();
            drop(streams);
        });
        (url, open)
    }

    fn patience(arrives_within: Duration, at_most: u64) -> Patience {
        Patience {
            connects_within: arrives_within,
            answers_within: arrives_within,
            arrives_within,
            at_most,
        }
    }

    const SOON: Duration = Duration::from_millis(200);
    const LATER: Duration = Duration::from_secs(30);

    fn head(length: usize) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
    }

    #[test]
    fn a_server_that_never_answers_fails_the_download() {
        let scratch = TempDir::new();
        let (url, _hold) = serve(|_| {});

        let error = file(&url, &scratch.join("download"), patience(SOON, 1 << 20)).unwrap_err();

        assert!(format!("{error:#}").contains("timeout"), "{error:#}");
    }

    #[test]
    fn an_archive_that_stops_arriving_fails_the_download() {
        let scratch = TempDir::new();
        let (url, _hold) = serve(|stream| {
            stream.write_all(head(1 << 20).as_bytes()).unwrap();
            stream.write_all(&[0; 1024]).unwrap();
        });

        let error = file(&url, &scratch.join("download"), patience(SOON, 1 << 20)).unwrap_err();

        assert!(format!("{error:#}").contains("timeout"), "{error:#}");
    }

    #[test]
    fn an_archive_past_the_size_allowed_fails_the_download() {
        let scratch = TempDir::new();
        let (url, _hold) = serve(|stream| {
            stream.write_all(head(64 << 10).as_bytes()).unwrap();
            let _ = stream.write_all(&vec![0; 64 << 10]);
        });
        let to = scratch.join("download");

        let error = file(&url, &to, patience(LATER, 1 << 10)).unwrap_err();

        assert!(format!("{error:#}").contains("larger than"), "{error:#}");
        assert!(std::fs::metadata(&to).unwrap().len() <= 1 << 10);
    }

    #[test]
    fn a_list_that_never_arrives_fails() {
        let (url, _hold) = serve(|_| {});

        let error = text(&url, &[], patience(SOON, 1 << 20)).unwrap_err();

        assert!(format!("{error:#}").contains("timeout"), "{error:#}");
    }

    #[test]
    fn what_arrives_as_allowed_is_taken_whole() {
        let scratch = TempDir::new();
        let serves = |body: &'static str| {
            serve(move |stream| {
                stream.write_all(head(body.len()).as_bytes()).unwrap();
                stream.write_all(body.as_bytes()).unwrap();
                stream.shutdown(std::net::Shutdown::Write).unwrap();
            })
        };
        let (list, _hold) = serves("{\"agents\": []}");
        let (archive, _held) = serves("#!/bin/sh\n");
        let to = scratch.join("download");

        let read = text(&list, &[("Accept", "application/json")], LIST).unwrap();
        file(&archive, &to, ARCHIVE).unwrap();

        assert_eq!(read, "{\"agents\": []}");
        let mut downloaded = String::new();
        File::open(&to)
            .unwrap()
            .read_to_string(&mut downloaded)
            .unwrap();
        assert_eq!(downloaded, "#!/bin/sh\n");
    }
}
