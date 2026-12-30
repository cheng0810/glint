//! Copying and moving without ever replacing a file.
use crate::file_actions::remove_moved;
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind},
    path::Path,
};

pub(crate) fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let data = source.metadata()?;
    if !data.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut copy = OpenOptions::new().write(true).create_new(true).open(to)?;
    let written = io::copy(&mut source, &mut copy).and_then(|_| {
        copy.set_modified(data.modified()?)?;
        // Some drives have one mode for every file, which is no reason to refuse the copy.
        let _ = copy.set_permissions(data.permissions());
        Ok(())
    });
    if written.is_err() {
        drop(copy);
        let _ = fs::remove_file(to);
    }
    written
}

/// `std::fs::rename` would replace an existing file.
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::{
        fs::{CWD, RenameFlags, renameat_with},
        io::Errno,
    };
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some network and older drives cannot promise that. A second name is refused if it is
        // taken, so the photo has one name or both, and never replaces another.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            fs::hard_link(from, to)?;
            remove_moved(from, to)
        }
        result => result.map_err(io::Error::from),
    }
}

pub(crate) fn is_taken(error: &io::Error, _target: &Path) -> bool {
    error.kind() == ErrorKind::AlreadyExists
}

pub(crate) fn on_other_drive(error: &io::Error) -> bool {
    error.kind() == ErrorKind::CrossesDevices
}

/// Puts the copy on the disk before the source goes.
pub(crate) fn finish_copy(_from: &Path, to: &Path) -> io::Result<()> {
    fs::File::open(to)?.sync_all()
}
