//! Opens the file manager at the folder of a photo.
use std::path::Path;

pub(crate) fn show(path: &Path) -> Result<(), String> {
    let folder = path
        .parent()
        .ok_or(crate::lang::tr("找不到資料夾", "The folder was not found"))?;
    super::shell_actions::open(folder.as_os_str())
}
