//! How much what Cox keeps holds on disk, measured for the telemetry:
//! the chats, the logs, what the conversations show, the stage's profile,
//! the sketches, the indexes of the maps, what Cox downloaded, the
//! playgrounds, and the worktrees Cox made in the projects.
//!
//! To measure a kind is to walk its folders, which takes as long as they
//! hold files: a second or more for a folder of worktrees with what
//! their builds left. So coxd measures seldom, every [`EVERY`], on a
//! thread of its own, one kind after another, never two passes at once,
//! and tells how long each kind took beside what it holds.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::Daemon;
use crate::storage::{self, Kept};
use crate::telemetry::{Gauge, Histogram, Telemetry};
use crate::worktrees::WORKTREES;

/// How long after coxd starts it first measures, once what it does as it
/// starts is done.
const FIRST: Duration = Duration::from_mins(2);

/// How often coxd measures after.
const EVERY: Duration = Duration::from_mins(30);

/// When coxd measures next, and whether it measures now.
#[derive(Default)]
pub(super) struct Measuring {
    next: Option<Instant>,
    busy: Arc<AtomicBool>,
}

impl Measuring {
    /// Whether a pass starts at `now`: it is due, and the last ended.
    /// The first is due [`FIRST`] after this is first asked.
    fn starts(&mut self, now: Instant) -> bool {
        let next = *self.next.get_or_insert(now + FIRST);
        if now < next || self.busy.swap(true, Ordering::Relaxed) {
            return false;
        }
        self.next = Some(now + EVERY);
        true
    }
}

/// A kind of what Cox keeps, as the telemetry names it, and where it is.
type Kind = (&'static str, Vec<PathBuf>);

/// The kinds of what this Cox keeps where it keeps what lasts, and the
/// worktrees it made in the projects at `projects`.
fn kinds(projects: &[PathBuf]) -> Vec<Kind> {
    let kept = |kinds: &[Kept]| kinds.iter().copied().filter_map(storage::path).collect();
    // The store with the files SQLite keeps beside it, which start with
    // its name.
    let chats = storage::path(Kept::Chats)
        .and_then(|store| {
            let name = store.file_name()?.to_str()?.to_owned();
            let beside = std::fs::read_dir(store.parent()?).ok()?;
            Some(
                beside
                    .filter_map(|entry| Some(entry.ok()?.path()))
                    .filter(|path| {
                        path.file_name()
                            .and_then(|file| file.to_str())
                            .is_some_and(|file| file.starts_with(&name))
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    vec![
        ("chats", chats),
        ("logs", kept(&[Kept::Logs])),
        ("media", kept(&[Kept::Media])),
        ("stage", kept(&[Kept::Stage])),
        ("sketches", kept(&[Kept::Sketches])),
        ("indexes", kept(&[Kept::Indexes, Kept::IndexBuilds])),
        (
            "downloads",
            kept(&[
                Kept::Downloads,
                Kept::ServerDownloads,
                Kept::IndexerDownloads,
            ]),
        ),
        ("playgrounds", kept(&[Kept::Playgrounds])),
        (
            "worktrees",
            projects
                .iter()
                .map(|project| project.join(WORKTREES))
                .collect(),
        ),
    ]
}

/// How many bytes the file at `path`, or every file under the folder
/// there, takes on disk: none for what is not there. A link is counted
/// as itself, not as what it names.
fn size(path: &Path) -> u64 {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    let own = metadata.blocks() * 512;
    if !metadata.is_dir() {
        return own;
    }
    let inside: u64 = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| size(&entry.path()))
        .sum();
    own + inside
}

/// Tells `telemetry` how much each of `kinds` holds on disk, and how long
/// it took to measure.
fn measure(telemetry: &Telemetry, kinds: &[Kind]) {
    for (kind, places) in kinds {
        let since = Instant::now();
        let bytes: u64 = places.iter().map(|place| size(place)).sum();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a size too large to be whole in a float is left out anyway"
        )]
        telemetry.set(Gauge::DiskSize, bytes as f64, &[kind]);
        telemetry.seconds(Histogram::DiskMeasureDuration, since, &[kind]);
    }
}

impl Daemon {
    /// Measures what Cox keeps on disk, for the telemetry, when it is due
    /// at `now` and the last pass ended: on a thread of its own.
    pub(super) fn measure_disk(&mut self, now: Instant) {
        if !self.telemetry.on() || !self.disk.starts(now) {
            return;
        }
        let projects: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|project| project.id.is_some() && !project.deleted)
            .map(|project| project.folder.clone())
            .collect();
        // Where Cox keeps what lasts is asked on this thread, which a
        // test gives a place of its own.
        let kinds = kinds(&projects);
        let (telemetry, busy) = (self.telemetry.clone(), Arc::clone(&self.disk.busy));
        let spawned = std::thread::Builder::new()
            .name("coxd's disk".to_owned())
            .spawn(move || {
                measure(&telemetry, &kinds);
                busy.store(false, Ordering::Relaxed);
            });
        if let Err(error) = spawned {
            tracing::warn!("what Cox keeps on disk is not measured: {error}");
            self.disk.busy.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::testing::{Collector, Held};
    use crate::testing::TempDir;

    #[test]
    fn a_pass_starts_seldom_and_never_while_the_last_runs() {
        let mut measuring = Measuring::default();
        let start = Instant::now();

        assert!(!measuring.starts(start));
        assert!(!measuring.starts(start + FIRST / 2));
        assert!(measuring.starts(start + FIRST));
        assert!(!measuring.starts(start + FIRST + EVERY), "the last runs");
        measuring.busy.store(false, Ordering::Relaxed);
        assert!(!measuring.starts(start + FIRST + EVERY / 2));
        assert!(measuring.starts(start + FIRST + EVERY));
    }

    #[test]
    fn a_kind_holds_what_every_file_under_its_folders_takes_on_disk() {
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let home = TempDir::new();
        storage::keep_on_this_thread(Some(home.join("data")));
        let logs = storage::path(Kept::Logs).unwrap();
        std::fs::create_dir_all(logs.join("old")).unwrap();
        std::fs::write(logs.join("run.jsonl"), vec![b'x'; 100_000]).unwrap();
        std::fs::write(logs.join("old").join("run.jsonl"), vec![b'x'; 50_000]).unwrap();
        let store = storage::path(Kept::Chats).unwrap();
        std::fs::write(&store, vec![b'x'; 20_000]).unwrap();
        std::fs::write(store.with_extension("sqlite-wal"), vec![b'x'; 20_000]).unwrap();
        let worktree = home.join("shop").join(WORKTREES).join("fix");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join("main.rs"), vec![b'x'; 30_000]).unwrap();

        measure(&telemetry, &kinds(&[home.join("shop")]));

        let sent = collector.sent_by(&telemetry);
        let holds = |kind: &str| {
            sent.iter()
                .find(|series| {
                    series.name == "cox.daemon.disk.size" && series.labels["kept"] == kind
                })
                .map(|series| match series.held {
                    Held::Now(bytes) => bytes,
                    held => panic!("{held:?}"),
                })
                .unwrap()
        };
        assert!(holds("logs") >= 150_000.0, "{}", holds("logs"));
        assert!(holds("logs") < 400_000.0, "{}", holds("logs"));
        assert!(holds("chats") >= 40_000.0, "{}", holds("chats"));
        assert!(holds("worktrees") >= 30_000.0, "{}", holds("worktrees"));
        assert!(
            holds("media") < 30_000.0,
            "none is kept: {}",
            holds("media")
        );
        let timed = sent
            .iter()
            .filter(|series| series.name == "cox.daemon.disk.measure.duration")
            .count();
        assert_eq!(timed, 9, "each kind is timed");
    }
}
