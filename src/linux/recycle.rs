//! Deleting to the trash, which Linux does not have yet. Nothing is deleted in its place.
use std::path::{Path, PathBuf};

pub struct Recycled {
    pub target: PathBuf,
}

#[derive(Debug, PartialEq)]
#[allow(dead_code)]
pub enum RestoreError {
    Gone,
    Failed(String),
}

pub fn cancelled() -> &'static str {
    crate::lang::tr("已取消", "Cancelled")
}

pub fn send(_path: &Path) -> Result<Recycled, String> {
    Err(super::shell_actions::unsupported())
}

pub fn restore(_recycled: &Recycled) -> Result<(), RestoreError> {
    Err(RestoreError::Failed(super::shell_actions::unsupported()))
}
