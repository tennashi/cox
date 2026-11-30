//! What `cox --mcp <socket>` does, for tests that have no Cox built: it
//! carries its standard input to a Unix socket, and what comes back to its
//! standard output, until either side hangs up.

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::thread;

/// Relays between standard input and output and `socket`. Fails as Cox's
/// relay does when nothing listens there: it says so and ends with 1.
pub fn run(socket: &Path) -> ExitCode {
    let server = match UnixStream::connect(socket) {
        Ok(server) => server,
        Err(error) => {
            eprintln!(
                "cox-fake-agent: cannot reach Cox at {}: {error}",
                socket.display()
            );
            return ExitCode::from(1);
        }
    };
    let Ok(mut to_server) = server.try_clone() else {
        return ExitCode::from(1);
    };
    thread::spawn(move || {
        let _ = pass(&mut io::stdin().lock(), &mut to_server);
        let _ = to_server.shutdown(Shutdown::Write);
    });
    match pass(&mut &server, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cox-fake-agent: {error}");
            ExitCode::from(1)
        }
    }
}

/// Passes on what `from` says to `to` as it comes, until `from` ends.
fn pass(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = [0; 8192];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => {
                to.write_all(&buffer[..read])?;
                to.flush()?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}
