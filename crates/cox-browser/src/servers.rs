//! The threads that answer requests for `cox:` addresses (see
//! [`crate::scheme`]): a fixed set of them, shared by every request, and
//! a bounded line of the requests that wait for one. A page that asks
//! faster than Cox answers then waits in the line, and is refused once
//! the line is full, rather than costing a thread, and the file handles
//! its answer opens, for each request it makes.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// What a thread does for one request.
pub(crate) type Job = Box<dyn FnOnce() + Send>;

/// At most `threads` threads, each named `name`, started as jobs first
/// need them and kept from then on, and at most `waiting` jobs that wait
/// for one of them.
pub(crate) struct Servers {
    name: &'static str,
    threads: usize,
    waiting: usize,
    line: Arc<Line>,
}

/// What the threads share with whoever offers them jobs.
#[derive(Default)]
struct Line {
    state: Mutex<State>,
    /// Told of each job offered, and of the end.
    offered: Condvar,
}

#[derive(Default)]
struct State {
    /// The jobs no thread took yet, the oldest first.
    jobs: VecDeque<Job>,
    /// How many threads there are.
    started: usize,
    /// How many of them are at a job.
    running: usize,
    /// Whether the [`Servers`] are gone, so that the threads end once
    /// no job is left.
    ended: bool,
}

impl Line {
    /// The state, whatever a thread that panicked left of it: a job runs
    /// with the lock let go, so it is whole.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What a thread does: each job in turn, the oldest first, until the
    /// [`Servers`] are gone.
    fn serve(&self) {
        let mut state = self.state();
        loop {
            let Some(job) = state.jobs.pop_front() else {
                if state.ended {
                    return;
                }
                state = self
                    .offered
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            state.running += 1;
            drop(state);
            // A job that panics would otherwise end the thread, and with
            // the last of them every `cox:` page. Rust's panic hook has
            // said what it panicked of already.
            let _ = catch_unwind(AssertUnwindSafe(job));
            state = self.state();
            state.running -= 1;
        }
    }
}

impl Servers {
    pub(crate) fn new(name: &'static str, threads: usize, waiting: usize) -> Self {
        Self {
            name,
            threads,
            waiting,
            line: Arc::default(),
        }
    }

    /// Has a thread run `job`, at once or after the jobs that wait
    /// already; or hands it back, not run, when as many jobs as may wait
    /// do, or when there is no thread and none can be started.
    pub(crate) fn offer(&self, job: Job) -> Result<(), Job> {
        let mut state = self.line.state();
        if state.jobs.len() + state.running >= self.threads + self.waiting {
            return Err(job);
        }
        let idle = state.started - state.running;
        if state.jobs.len() >= idle && state.started < self.threads {
            let line = self.line.clone();
            let thread = std::thread::Builder::new()
                .name(self.name.to_owned())
                .spawn(move || line.serve());
            match thread {
                Ok(_) => state.started += 1,
                Err(error) => {
                    tracing::error!("cannot start a {} thread: {error}", self.name);
                    if state.started == 0 {
                        return Err(job);
                    }
                    // The threads there are take it in its turn.
                }
            }
        }
        state.jobs.push_back(job);
        drop(state);
        self.line.offered.notify_one();
        Ok(())
    }
}

impl Drop for Servers {
    /// The threads end once they ran the jobs that wait.
    fn drop(&mut self) {
        self.line.state().ended = true;
        self.line.offered.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use super::Servers;

    /// How long a test waits for what a job tells it before it fails,
    /// rather than hang.
    const PATIENCE: Duration = Duration::from_secs(30);

    /// What jobs wait at until the test opens it.
    #[derive(Default)]
    struct Gate {
        open: Mutex<bool>,
        opened: Condvar,
    }

    impl Gate {
        fn wait(&self) {
            let mut open = self.open.lock().unwrap();
            while !*open {
                open = self.opened.wait(open).unwrap();
            }
        }

        fn open(&self) {
            *self.open.lock().unwrap() = true;
            self.opened.notify_all();
        }
    }

    fn told(from: &Receiver<()>, times: usize) {
        for _ in 0..times {
            from.recv_timeout(PATIENCE).unwrap();
        }
    }

    #[test]
    fn no_more_jobs_run_at_once_than_there_are_threads_and_each_runs() {
        const THREADS: usize = 3;
        const JOBS: usize = 40;
        let servers = Servers::new("test-serve", THREADS, JOBS);
        let gate = Arc::new(Gate::default());
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let (started, starts) = channel();
        let (ended, ends) = channel();
        for _ in 0..JOBS {
            let (gate, running, most) = (gate.clone(), running.clone(), most.clone());
            let (started, ended) = (started.clone(), ended.clone());
            let offered = servers.offer(Box::new(move || {
                most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                started.send(()).unwrap();
                gate.wait();
                running.fetch_sub(1, Ordering::SeqCst);
                ended.send(()).unwrap();
            }));
            assert!(offered.is_ok());
        }
        told(&starts, THREADS);
        gate.open();
        told(&ends, JOBS);
        assert_eq!(most.load(Ordering::SeqCst), THREADS);
    }

    #[test]
    fn a_job_beyond_those_that_run_and_wait_is_refused_at_once() {
        const THREADS: usize = 2;
        const WAITING: usize = 3;
        let servers = Servers::new("test-serve", THREADS, WAITING);
        let gate = Arc::new(Gate::default());
        let (ended, ends) = channel();
        for _ in 0..THREADS + WAITING {
            let (gate, ended) = (gate.clone(), ended.clone());
            let offered = servers.offer(Box::new(move || {
                gate.wait();
                ended.send(()).unwrap();
            }));
            assert!(offered.is_ok());
        }
        let ran = Arc::new(AtomicBool::new(false));
        let refused = {
            let ran = ran.clone();
            servers.offer(Box::new(move || ran.store(true, Ordering::SeqCst)))
        };
        assert!(refused.is_err());
        // Handed back, not kept: nothing else holds what it would have set.
        drop(refused);
        assert_eq!(Arc::strong_count(&ran), 1);
        gate.open();
        told(&ends, THREADS + WAITING);
        assert!(!ran.load(Ordering::SeqCst));
    }

    #[test]
    fn a_job_that_panics_costs_no_thread() {
        let servers = Servers::new("test-serve", 1, 4);
        let (ended, ends) = channel();
        for _ in 0..3 {
            assert!(servers.offer(Box::new(|| panic!("a job panics"))).is_ok());
        }
        let offered = servers.offer(Box::new(move || ended.send(()).unwrap()));
        assert!(offered.is_ok());
        told(&ends, 1);
    }
}
