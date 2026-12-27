//! The tools Cox hands the agent, as MCP servers the agent starts for the
//! chat.
//!
//! For the stage's pages, that is the Chrome `DevTools` MCP server,
//! connected to the stage's remote debugging port through the chat's
//! door, a port coxd keeps while the agent runs, and the relay of the
//! window that runs now: the agent reads and drives the page the human
//! sees, and the stage shows where. It runs on Node through `npx`, which fetches it the first time.
//!
//! The rest are Cox's own tools, which Cox itself serves (see
//! [`crate::agent::mcp`]).

use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;

use cox_acp::McpServer;

/// The name every agent is handed Cox's own tools by.
pub const COX: &str = "cox";

/// The name every agent is handed the stage's tools by.
pub const STAGE: &str = "stage";

/// The names Cox hands every agent its own servers by: `mcp.json` may
/// list no server by one of them, so a call an agent says is of one is
/// of Cox's own (see [`crate::agent::setup::McpTool`]).
pub const COXS_OWN: [&str; 2] = [COX, STAGE];

/// The Chrome `DevTools` MCP server, at the version Cox was tried with.
const DEVTOOLS_MCP: &str = "chrome-devtools-mcp@1.11.0";

/// The folder of temporary files every agent writes to, whatever the
/// system's own: Claude Code keeps its scratchpad there, under
/// `/tmp/claude-<uid>`, where macOS's `TMPDIR` is elsewhere.
#[cfg(unix)]
const TMP: &str = "/tmp";

/// The MCP server that gives the agent the stage, through the chat's
/// door on `door`, a port of coxd's that stays while the agent runs and
/// leads to the relay of the window that runs now, for a chat working in
/// `cwd`. It names the stage's secret in the address it connects to,
/// which the door and the relay let it in by (see
/// [`crate::host::secret::stage`]). It runs with the `npx` found on `path`, a
/// value of `PATH`, or is `None` when there is none, or no secret.
#[must_use]
pub fn stage(door: u16, cwd: &Path, path: &OsStr) -> Option<McpServer> {
    let Some(npx) = find("npx", path) else {
        tracing::warn!("no npx on PATH, so the agent gets no tools for the stage");
        return None;
    };
    let secret = crate::host::secret::stage()
        .inspect_err(|error| tracing::error!("the agent gets no tools for the stage: {error:#}"))
        .ok()?;
    Some(McpServer {
        name: STAGE.to_owned(),
        command: npx,
        args: vec![
            "-y".to_owned(),
            DEVTOOLS_MCP.to_owned(),
            // The browser's own path, then the secret.
            "--wsEndpoint".to_owned(),
            format!("ws://127.0.0.1:{door}/devtools/browser/{}", secret.told()),
            // Both send data to Google unless turned off: usage statistics,
            // and the page's URL to look up field data for performance
            // traces. That is the human's call, not Cox's.
            "--no-usage-statistics".to_owned(),
            "--no-performance-crux".to_owned(),
        ]
        .into_iter()
        .chain(workspaces(cwd))
        .collect(),
        env: Vec::new(),
    })
}

/// Where the server's tools that read or write files, as a screenshot's
/// `filePath`, may: the chat's folder, and the folder of temporary
/// files, beside the system's own, which the server allows anyway.
/// Unless told, it allows only the system's, which on macOS is not
/// `/tmp`, so a screenshot to the agent's scratchpad was refused there.
fn workspaces(cwd: &Path) -> Vec<String> {
    let mut folders = vec![cwd.to_string_lossy().into_owned()];
    #[cfg(unix)]
    folders.push(TMP.to_owned());
    folders
        .into_iter()
        .flat_map(|folder| ["--workspace".to_owned(), folder])
        .collect()
}

/// The MCP server of Cox's own tools for one chat: `exe`, the `cox` that
/// runs, as the bridge to the chat's server on `socket`.
#[must_use]
pub fn cox(exe: PathBuf, socket: &Path) -> McpServer {
    bridged(COX, exe, socket)
}

/// An MCP server coxd serves on `socket`, as the agent starts it and
/// knows it by `name`: `exe`, the `cox` that runs, as the bridge between
/// the agent and the socket (see [`crate::agent::mcp::bridge`]).
#[must_use]
pub fn bridged(name: &str, exe: PathBuf, socket: &Path) -> McpServer {
    McpServer {
        name: name.to_owned(),
        command: exe,
        args: vec![
            crate::agent::mcp::OPTION.to_owned(),
            socket.to_string_lossy().into_owned(),
        ],
        env: Vec::new(),
    }
}

/// The first `program` in the directories of `path` that can be run,
/// as a shell finds it.
pub(crate) fn find(program: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|directory| directory.join(program))
        .find(|candidate| runs(candidate))
}

/// Whether `file` is a file that someone may run.
pub(crate) fn runs(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    file.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_stage_is_the_devtools_server_through_the_door() {
        let (bin, notes) = (TempDir::new(), TempDir::new());
        crate::testing::program(&bin.join("npx"));
        // A file of that name that cannot be run is not the program.
        fs::write(notes.join("npx"), "").unwrap();
        let path =
            std::env::join_paths([bin.join("missing"), notes.to_path_buf(), bin.to_path_buf()])
                .unwrap();

        let data = TempDir::new();
        crate::host::storage::keep_on_this_thread(Some(data.to_path_buf()));

        let server = stage(4321, Path::new("/work/app"), &path);

        let server = server.expect("npx is on the path");
        let secret = crate::host::secret::stage().unwrap();
        crate::host::storage::keep_on_this_thread(None);
        assert_eq!(server.name, "stage");
        assert_eq!(server.command, bin.join("npx"));
        assert_eq!(
            server.args[1..4],
            [
                DEVTOOLS_MCP,
                "--wsEndpoint",
                &format!("ws://127.0.0.1:4321/devtools/browser/{}", secret.told())
            ]
        );
        // The chat's folder and /tmp, where the agent keeps its scratch.
        assert_eq!(
            server.args[6..],
            ["--workspace", "/work/app", "--workspace", "/tmp"]
        );
    }

    #[test]
    fn a_bridged_server_is_the_cox_that_runs_told_the_socket() {
        let server = bridged("slack", "/bin/cox".into(), Path::new("/run/mcp/slack"));

        assert_eq!(
            server,
            McpServer {
                name: "slack".to_owned(),
                command: "/bin/cox".into(),
                args: vec!["--mcp".to_owned(), "/run/mcp/slack".to_owned()],
                env: Vec::new(),
            }
        );
        assert_eq!(cox("/bin/cox".into(), Path::new("/run/chat")).name, "cox");
    }

    #[test]
    fn there_is_no_stage_without_npx() {
        let empty = TempDir::new();
        assert_eq!(stage(4321, Path::new("/work/app"), empty.as_os_str()), None);
    }
}
