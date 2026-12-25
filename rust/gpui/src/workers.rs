//! Threads that draw and read pages.
//!
//! They are not GPUI's own, because a page can take long and nest deep: macOS gives the threads of its queues
//! 512 KB of stack.

use std::{
    collections::VecDeque,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use futures_channel::oneshot;

struct Job {
    run: Box<dyn FnOnce() + Send>,
    /// Counts for [`Workers::longest`].
    timed: bool,
}

const STACK: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    threads: usize,
    idle: usize,
    /// When each timed job under way began, by a number of its own.
    running: Vec<(u64, Instant)>,
    begun: u64,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> { self.queue.lock().unwrap_or_else(|e| e.into_inner()) }

    fn work(&self) {
        let mut queue = self.lock();
        loop {
            if queue.closed { return; }
            if let Some(job) = queue.jobs.pop_front() {
                let id = queue.begun;
                queue.begun += 1;
                if job.timed { queue.running.push((id, Instant::now())); }
                drop(queue);
                // Whoever waits for the answer learns that there is none.
                let _ = catch_unwind(AssertUnwindSafe(job.run));
                queue = self.lock();
                queue.running.retain(|r| r.0 != id);
            } else {
                queue.idle += 1;
                queue = self.wake.wait(queue).unwrap_or_else(|e| e.into_inner());
                queue.idle -= 1;
            }
        }
    }
}

/// Starts threads as they are needed, and ends them when it is dropped. Jobs not yet begun are dropped too.
pub(crate) struct Workers {
    shared: Arc<Shared>,
    most: usize,
}

impl Workers {
    /// With `most` at 0, jobs run at once on the caller's thread, which is what GPUI's test scheduler needs.
    pub fn new(most: usize) -> Self { Self { shared: Arc::default(), most } }

    /// Runs `job` and hands back its answer; `Canceled` if it panicked.
    pub fn run<T: Send + 'static>(&self, job: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> { self.queue(true, job) }

    /// Like [`Workers::run`], for a job that may take as long as it needs.
    pub fn run_untimed<T: Send + 'static>(&self, job: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> { self.queue(false, job) }

    /// Whether a timed job is waiting or under way.
    pub fn busy(&self) -> bool {
        let queue = self.shared.lock();
        !queue.running.is_empty() || queue.jobs.iter().any(|j| j.timed)
    }

    /// How long the oldest timed job has been under way.
    pub fn longest(&self) -> Option<Duration> { self.shared.lock().running.iter().map(|r| r.1.elapsed()).max() }

    /// As if a job had begun and got stuck.
    #[cfg(test)]
    pub fn pretend_stuck(&self) { self.shared.lock().running.push((u64::MAX, Instant::now())); }

    fn queue<T: Send + 'static>(&self, timed: bool, job: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (send, receive) = oneshot::channel();
        let job = Job { run: Box::new(move || { let _ = send.send(job()); }), timed };
        if self.most == 0 {
            (job.run)();
            return receive;
        }
        let mut queue = self.shared.lock();
        queue.jobs.push_back(job);
        if queue.idle < queue.jobs.len() && queue.threads < self.most {
            let shared = self.shared.clone();
            let started = thread::Builder::new().name("pdf".into()).stack_size(STACK).spawn(move || shared.work());
            queue.threads += usize::from(started.is_ok());
        }
        // Without a single thread nobody would ever answer.
        if queue.threads == 0 { queue.jobs.clear(); }
        drop(queue);
        self.shared.wake.notify_one();
        receive
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        let mut queue = self.shared.lock();
        queue.closed = true;
        let left = std::mem::take(&mut queue.jobs);
        drop(queue);
        self.shared.wake.notify_all();
        drop(left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn jobs_run_side_by_side_and_survive_a_panic() {
        let workers = Workers::new(2);
        let (a, b) = (mpsc::channel(), mpsc::channel());
        let done = mpsc::channel();
        // Each job waits for the other, so both must be running.
        let (to_b, from_a, out) = (b.0, a.1, done.0.clone());
        let _first = workers.run(move || { to_b.send(()).unwrap(); from_a.recv().unwrap(); out.send(1).unwrap(); });
        let (to_a, from_b, out) = (a.0, b.1, done.0.clone());
        let _second = workers.run(move || { to_a.send(()).unwrap(); from_b.recv().unwrap(); out.send(1).unwrap(); });
        assert_eq!(done.1.recv().unwrap() + done.1.recv().unwrap(), 2);
        for _ in 0..4 { drop(workers.run(|| panic!("on purpose"))); }
        let out = done.0;
        let _last = workers.run(move || out.send(3).unwrap());
        assert_eq!(done.1.recv().unwrap(), 3);
        while workers.busy() { thread::yield_now(); }
        assert_eq!(workers.longest(), None);
    }

    #[test]
    fn only_timed_jobs_are_timed() {
        let workers = Workers::new(2);
        let (go, wait) = mpsc::channel::<()>();
        let _saving = workers.run_untimed(move || wait.recv());
        assert!(!workers.busy());
        let (go_too, wait) = mpsc::channel::<()>();
        let _drawing = workers.run(move || wait.recv());
        while workers.longest().is_none_or(|t| t < Duration::from_millis(5)) { thread::yield_now(); }
        go_too.send(()).unwrap();
        while workers.busy() { thread::yield_now(); }
        assert_eq!(workers.longest(), None);
        go.send(()).unwrap();
    }
}
