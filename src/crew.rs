//! Threads that are started before their work is there. While Windows loads the graphics driver, a
//! new thread does not get to run, which would hold up the first photo.
use crate::photo_loader::{set_thread_priority, thread_priority};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};

/// Helps the thread that started it, at the same priority. The threads end once it is dropped.
pub(crate) struct Crew {
    helpers: Vec<Sender<Arc<Job>>>,
}

struct Job {
    /// Lives until `left` is zero, which `Crew::run` waits for.
    work: *const (dyn Fn(usize) + Sync),
    count: usize,
    next: AtomicUsize,
    left: Mutex<usize>,
    done: Condvar,
    failed: AtomicBool,
}
// SAFETY: the work can be shared between threads, and `Job::help` only uses it while it lives.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    /// Does one part after another until every one has been taken.
    fn help(&self) {
        loop {
            let part = self.next.fetch_add(1, Ordering::Relaxed);
            if part >= self.count {
                return;
            }
            // SAFETY: this part is still counted in `left`, so `Crew::run` has not returned.
            let work = unsafe { &*self.work };
            if catch_unwind(AssertUnwindSafe(|| work(part))).is_err() {
                self.failed.store(true, Ordering::Relaxed);
            }
            let mut left = self.left.lock().unwrap();
            *left -= 1;
            if *left == 0 {
                self.done.notify_all();
            }
        }
    }
}

impl Crew {
    /// Starts one thread less than `threads`, because the caller works as well.
    pub(crate) fn new(threads: usize) -> Self {
        let priority = thread_priority();
        let helpers = (1..threads)
            .map(|_| {
                let (sender, jobs) = mpsc::channel::<Arc<Job>>();
                std::thread::spawn(move || {
                    set_thread_priority(priority);
                    for job in jobs {
                        job.help();
                    }
                });
                sender
            })
            .collect();
        Self { helpers }
    }

    /// Does `count` parts of a piece of work and gives their results in order. A thread that has
    /// not begun yet is not waited for: the others do its share.
    pub(crate) fn run<T: Send>(&self, count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
        let results: Vec<_> = (0..count).map(|_| Mutex::new(None)).collect();
        let part = |i: usize| {
            let result = work(i);
            *results[i].lock().unwrap() = Some(result);
        };
        let part: *const (dyn Fn(usize) + Sync + '_) = &part;
        let job = Arc::new(Job {
            // SAFETY: only the lifetime changes. Nothing uses the work after this function.
            work: unsafe {
                std::mem::transmute::<
                    *const (dyn Fn(usize) + Sync + '_),
                    *const (dyn Fn(usize) + Sync + 'static),
                >(part)
            },
            count,
            next: AtomicUsize::new(0),
            left: Mutex::new(count),
            done: Condvar::new(),
            failed: AtomicBool::new(false),
        });
        // To all of them, as some may not have begun.
        for helper in &self.helpers {
            let _ = helper.send(job.clone());
        }
        job.help();
        let mut left = job.left.lock().unwrap();
        while *left > 0 {
            left = job.done.wait(left).unwrap();
        }
        drop(left);
        assert!(!job.failed.load(Ordering::Relaxed), "a thread failed");
        let results = results.into_iter();
        results
            .map(|result| result.into_inner().unwrap().unwrap())
            .collect()
    }
}

/// Something made on another thread while this one is busy, or on this one if that has not begun.
pub(crate) struct Ahead<T> {
    make: Arc<Mutex<Option<Box<dyn FnOnce() -> T + Send>>>>,
    made: Receiver<T>,
}

impl<T: Send + 'static> Ahead<T> {
    pub(crate) fn new(make: impl FnOnce() -> T + Send + 'static) -> Self {
        let priority = thread_priority();
        let make: Box<dyn FnOnce() -> T + Send> = Box::new(make);
        let make = Arc::new(Mutex::new(Some(make)));
        let (sender, made) = mpsc::channel();
        let theirs = make.clone();
        std::thread::spawn(move || {
            set_thread_priority(priority);
            let make = theirs.lock().unwrap().take();
            if let Some(make) = make {
                let _ = sender.send(make());
            }
        });
        Self { make, made }
    }

    pub(crate) fn get(self) -> T {
        let make = self.make.lock().unwrap().take();
        match make {
            Some(make) => make(),
            None => self.made.recv().expect("the other thread failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_part_is_done_once_and_in_order() {
        for threads in [0, 1, 2, 6] {
            let crew = Crew::new(threads);
            for count in [0, 1, 2, 7, 100] {
                let base = vec![10; count];
                let results = crew.run(count, |i| base[i] + i);
                assert!(results.into_iter().eq(10..10 + count));
            }
        }
    }

    #[test]
    fn a_busy_helper_is_not_waited_for() {
        let crew = Crew::new(2);
        let (begin, wait) = mpsc::channel::<()>();
        let (began, busy) = mpsc::channel();
        let wait = Mutex::new(wait);
        let blocking: &(dyn Fn(usize) + Sync) = &move |_| {
            began.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
        };
        // The helper gets the only part, as this thread does not take one.
        let job = Arc::new(Job {
            // SAFETY: the job is over before this test ends.
            work: unsafe {
                std::mem::transmute::<
                    *const (dyn Fn(usize) + Sync + '_),
                    *const (dyn Fn(usize) + Sync + 'static),
                >(blocking)
            },
            count: 1,
            next: AtomicUsize::new(0),
            left: Mutex::new(1),
            done: Condvar::new(),
            failed: AtomicBool::new(false),
        });
        crew.helpers[0].send(job.clone()).unwrap();
        busy.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(crew.run(5, |i| i), [0, 1, 2, 3, 4]);
        begin.send(()).unwrap();
        let mut left = job.left.lock().unwrap();
        while *left > 0 {
            left = job.done.wait(left).unwrap();
        }
    }

    #[test]
    fn something_is_made_once_by_whoever_comes_first() {
        for wait in [0, 20] {
            let made = Arc::new(AtomicUsize::new(0));
            let count = made.clone();
            let ahead = Ahead::new(move || count.fetch_add(1, Ordering::Relaxed) + 7);
            std::thread::sleep(Duration::from_millis(wait));
            assert_eq!(ahead.get(), 7);
            assert_eq!(made.load(Ordering::Relaxed), 1);
        }
        // The other thread has not begun.
        let (_sender, made) = mpsc::channel();
        let make: Box<dyn FnOnce() -> u8 + Send> = Box::new(|| 3);
        let make = Arc::new(Mutex::new(Some(make)));
        assert_eq!(Ahead { make, made }.get(), 3);
    }

    #[test]
    fn a_failure_reaches_the_caller_after_the_other_parts() {
        let crew = Crew::new(3);
        let finished = AtomicUsize::new(0);
        let failed = catch_unwind(AssertUnwindSafe(|| {
            crew.run(20, |i| {
                assert!(i != 3, "expected by this test");
                finished.fetch_add(1, Ordering::Relaxed);
            })
        }));
        assert!(failed.is_err());
        assert_eq!(finished.load(Ordering::Relaxed), 19);
        assert_eq!(crew.run(2, |i| i), [0, 1]);
    }
}
