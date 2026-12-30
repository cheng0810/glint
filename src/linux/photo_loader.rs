//! The priority of threads.

/// The niceness, which Linux keeps for each thread.
pub(crate) fn thread_priority() -> i32 {
    rustix::process::getpriority_process(None).unwrap_or(0)
}

pub(crate) fn set_thread_priority(priority: i32) {
    let _ = rustix::process::setpriority_process(None, priority);
}
