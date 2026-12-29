//! Watching the open folder, which Linux does not have yet. The folder then stays as it was
//! opened, like a network folder that Windows cannot watch.
use std::path::{Path, PathBuf};

pub struct Watch;

impl Watch {
    pub fn start(
        _folder: PathBuf,
        _changed: impl FnMut(Option<&Path>) -> bool + Send + 'static,
    ) -> Option<Self> {
        None
    }
}
