//! The Unix sockets Cox listens on, as coxd's for its windows and each
//! chat's for its agent's tools, which only the human's own processes
//! reach: a socket is the human's alone as a file (see [`bind`]), and a
//! process of anyone else's that connects all the same, as where the
//! folder it is in was opened to others, is turned away as it comes (see
//! [`Listener::accept`]), since what is said there is taken as the
//! human's, as a line sent to a chat.
//!
//! Every socket Cox listens on is made here, so that none is left to how
//! the folder it is in happens to be kept: `clippy.toml` refuses a socket
//! bound anywhere else.

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::path::Path;

use tokio::net::{UnixListener, UnixStream};

/// What lets the human alone at a socket.
const OWNER_ONLY: u32 = 0o600;

/// A socket that is bound, and takes no one yet: bound where no runtime
/// runs, as the window binds its own before the thread that answers on it
/// starts.
#[derive(Debug)]
pub struct Bound(StdUnixListener);

/// Binds `socket`, a new path, as the human's alone.
///
/// # Errors
///
/// When the socket cannot be made, or made the human's alone.
#[expect(
    clippy::disallowed_methods,
    reason = "where every socket of Cox's is bound"
)]
pub fn bind(socket: &Path) -> io::Result<Bound> {
    let listener = StdUnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(OWNER_ONLY))?;
    listener.set_nonblocking(true)?;
    Ok(Bound(listener))
}

impl Bound {
    /// Listens on it, on the runtime this is called in.
    ///
    /// # Errors
    ///
    /// When no runtime takes it.
    pub fn listen(self) -> io::Result<Listener> {
        Ok(Listener {
            listener: UnixListener::from_std(self.0)?,
            human: human(),
        })
    }
}

/// A socket Cox listens on, which takes the human's own processes only.
#[derive(Debug)]
pub struct Listener {
    listener: UnixListener,
    /// The user whose processes it takes.
    human: libc::uid_t,
}

impl Listener {
    /// The next process of the human's to connect. One of anyone else's,
    /// or one the system does not say whose it is, is turned away, and
    /// said in the log.
    ///
    /// # Errors
    ///
    /// When the socket takes no more.
    pub async fn accept(&self) -> io::Result<UnixStream> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            match stream.peer_cred() {
                Ok(peer) if peer.uid() == self.human => return Ok(stream),
                Ok(peer) => tracing::warn!(
                    uid = peer.uid(),
                    "a process of another user's was turned away from a socket"
                ),
                Err(error) => tracing::warn!(
                    "a process was turned away from a socket: the system does not say whose it is: {error}"
                ),
            }
        }
    }
}

/// The user this process runs as.
fn human() -> libc::uid_t {
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncReadExt as _;

    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_socket_is_the_humans_alone() {
        let folder = TempDir::new();
        let socket = folder.join("socket");
        let _bound = bind(&socket).unwrap();

        let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[tokio::test]
    async fn a_process_of_the_humans_is_taken() {
        let folder = TempDir::new();
        let socket = folder.join("socket");
        let listener = bind(&socket).unwrap().listen().unwrap();

        let _came = UnixStream::connect(&socket).await.unwrap();

        tokio::time::timeout(Duration::from_secs(10), listener.accept())
            .await
            .expect("the human's own process is taken")
            .unwrap();
    }

    #[tokio::test]
    async fn a_process_of_another_users_is_turned_away() {
        let folder = TempDir::new();
        let socket = folder.join("socket");
        let mut listener = bind(&socket).unwrap().listen().unwrap();
        // This process, as one of another user's comes to it.
        listener.human = human().wrapping_add(1);

        let mut came = UnixStream::connect(&socket).await.unwrap();
        let mut said = Vec::new();
        tokio::select! {
            taken = listener.accept() => panic!("it was taken: {taken:?}"),
            read = came.read_to_end(&mut said) => {
                // Hung up on, and told nothing.
                read.unwrap();
                assert_eq!(said, b"");
            }
        }
    }
}
