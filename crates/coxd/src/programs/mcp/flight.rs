//! An authorization in flight, between "the browser opens" and "the code
//! came back", and the listener its callback comes to.
//!
//! The listener and the address the human pastes meet at [`matched`]:
//! both are an address that carries a `state`, which says whose flight it
//! is for.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener as StdTcpListener};
use std::rc::{Rc, Weak};

use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::{Request, Response};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

use super::hub::Asked;
use super::oauth::{Callback, Endpoints, Pkce};

/// What became of an address a browser was sent back to, as the page the
/// listener answers says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Took {
    /// It carried the code of an authorization in flight, which is
    /// being exchanged.
    Code,
    /// The provider, or the human there, said no to an authorization in
    /// flight.
    Denied,
    /// No authorization waits for it, as one given up, or one of
    /// another Cox.
    Nothing,
}

impl Took {
    /// The page the browser shows.
    fn page(self) -> &'static str {
        match self {
            Self::Code => {
                "<!doctype html><meta charset=\"utf-8\"><title>Cox</title>\
                 <p>Cox heard from the provider. You can close this tab and go back to Cox.</p>"
            }
            Self::Denied => {
                "<!doctype html><meta charset=\"utf-8\"><title>Cox</title>\
                 <p>The provider said no, so Cox is not connected. Cox's settings say why.</p>"
            }
            Self::Nothing => {
                "<!doctype html><meta charset=\"utf-8\"><title>Cox</title>\
                 <p>Nothing in Cox waits for this address: the authorization was given up, or \
                 is not this Cox's. Connect again from Cox's settings.</p>"
            }
        }
    }
}

/// One authorization in flight: all that the exchange needs, and what
/// stops with it.
pub struct Flight {
    /// The `state` sent, which the callback must name.
    pub state: String,
    /// The proof the exchange is made with.
    pub pkce: Pkce,
    /// Where the server authorizes, as discovered for this flight.
    pub endpoints: Endpoints,
    /// The address the browser opens, as told in the row.
    pub authorize: url::Url,
    /// Where the provider sends the browser back, which the exchange
    /// names again, as the entry said when the flight began.
    pub redirect: url::Url,
    /// Gives the flight up after a while.
    _expiry: Aborted,
    /// Keeps the listener of its port up while any flight holds one, or
    /// `None` when the human is to paste.
    listener: Option<Rc<Listener>>,
}

impl Flight {
    /// The flight sent with `state` and proven with `pkce`, whose
    /// browser opens `authorize` and is sent back to `redirect`, heard by
    /// `listener`, if one is up, and given up when `expiry` ends.
    pub fn new(
        state: String,
        pkce: Pkce,
        endpoints: Endpoints,
        (authorize, redirect): (url::Url, url::Url),
        listener: Option<Rc<Listener>>,
        expiry: AbortHandle,
    ) -> Self {
        Self {
            state,
            pkce,
            endpoints,
            authorize,
            redirect,
            _expiry: Aborted(expiry),
            listener,
        }
    }

    /// Whether the callback's listener is up; if not, the human pastes.
    pub fn listening(&self) -> bool {
        self.listener.is_some()
    }
}

/// A task that stops when this is dropped.
pub struct Aborted(pub AbortHandle);

impl Drop for Aborted {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The callback's listener on one port of this Mac, `127.0.0.1` and
/// `::1`, up only while a flight holds it (hyper, as the phone's page).
/// It passes the request's path and query to the hub as
/// [`Asked::Redirected`], the same road as a paste, and answers the page
/// of what the hub took of it (see [`Took`]).
pub struct Listener {
    /// The tasks that accept, one for each address it listens on.
    _serving: Vec<Aborted>,
}

/// The listeners up now, by port: two servers whose redirects share a
/// port share a listener. `Weak`, so the last flight to end closes it.
#[derive(Default)]
pub struct Listeners(HashMap<u16, Weak<Listener>>);

impl Listeners {
    /// The listener on `port`, started if none is up, which tells the
    /// hub on `redirected`; or `None`, with a warning, when the port
    /// cannot be had: the flight goes on, by paste.
    pub fn on(&mut self, port: u16, redirected: &UnboundedSender<Asked>) -> Option<Rc<Listener>> {
        if let Some(listener) = self.0.get(&port).and_then(Weak::upgrade) {
            return Some(listener);
        }
        let addresses: [SocketAddr; 2] = [
            (Ipv4Addr::LOCALHOST, port).into(),
            (Ipv6Addr::LOCALHOST, port).into(),
        ];
        let serving: Vec<Aborted> = addresses
            .into_iter()
            .filter_map(|address| {
                let bound = StdTcpListener::bind(address).and_then(|listener| {
                    listener.set_nonblocking(true)?;
                    tokio::net::TcpListener::from_std(listener)
                });
                match bound {
                    Ok(listener) => {
                        let serving = tokio::task::spawn_local(serve(listener, redirected.clone()));
                        Some(Aborted(serving.abort_handle()))
                    }
                    Err(error) => {
                        tracing::debug!("no callback is heard on {address}: {error}");
                        None
                    }
                }
            })
            .collect();
        if serving.is_empty() {
            tracing::warn!(
                port,
                "the callback's port cannot be listened on: the human pastes the address instead"
            );
            return None;
        }
        let listener = Rc::new(Listener { _serving: serving });
        self.0.insert(port, Rc::downgrade(&listener));
        Some(listener)
    }
}

/// Tells the hub the path and query of each request that comes to
/// `listener` on `redirected`, and answers the page of what it took.
async fn serve(listener: tokio::net::TcpListener, redirected: UnboundedSender<Asked>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::warn!("a callback could not come: {error}");
                continue;
            }
        };
        let redirected = redirected.clone();
        tokio::task::spawn_local(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let asked = request
                    .uri()
                    .path_and_query()
                    .map_or_else(|| request.uri().path().to_owned(), ToString::to_string);
                let (took, taken) = oneshot::channel();
                let _ = redirected.send(Asked::Redirected {
                    redirected: asked,
                    took: Some(took),
                });
                async move {
                    let took = taken.await.unwrap_or(Took::Nothing);
                    let mut page =
                        Response::new(Full::new(Bytes::from_static(took.page().as_bytes())));
                    page.headers_mut().insert(
                        hyper::header::CONTENT_TYPE,
                        hyper::header::HeaderValue::from_static("text/html; charset=utf-8"),
                    );
                    Ok::<_, Infallible>(page)
                }
            });
            if let Err(error) = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
            {
                tracing::debug!("a callback's connection ended: {error}");
            }
        });
    }
}

/// Which flight a callback is for, and what it says. Pure: the flights,
/// each a server's name and the `state` it sent, are told apart by
/// `state` alone, so a paste needs no server named right, and a stale or
/// forged callback matches none.
///
/// # Errors
///
/// When `redirected` carries no callback, or one for no flight, in the
/// human's words.
pub fn matched<'a>(
    redirected: &str,
    mut flights: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<(&'a str, Callback), String> {
    let callback = Callback::parse(redirected)?;
    let state = match &callback {
        Callback::Code { state, .. } => Some(state.as_str()),
        Callback::Denied { state, .. } => state.as_deref(),
    };
    let flight = state.and_then(|state| flights.find(|(_, sent)| *sent == state));
    match flight {
        Some((server, _)) => Ok((server, callback)),
        None => Err("That address is for no authorization under way.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLIGHTS: [(&str, &str); 2] = [("slack", "s1"), ("github", "s2")];

    #[test]
    fn a_callback_is_for_the_flight_whose_state_it_names() {
        let code = matched("/callback?code=c&state=s2", FLIGHTS.into_iter());
        let denied = matched(
            "https://example.com/back?error=access_denied&state=s1",
            FLIGHTS.into_iter(),
        );

        assert!(matches!(code, Ok(("github", Callback::Code { .. }))));
        assert!(matches!(denied, Ok(("slack", Callback::Denied { .. }))));
    }

    #[test]
    fn a_stale_or_forged_callback_is_for_no_flight() {
        assert!(matched("/callback?code=c&state=old", FLIGHTS.into_iter()).is_err());
        assert!(matched("/callback?error=access_denied", FLIGHTS.into_iter()).is_err());
        assert!(matched("/favicon.ico", FLIGHTS.into_iter()).is_err());
        assert!(matched("/callback?code=c&state=s1", std::iter::empty()).is_err());
    }
}
