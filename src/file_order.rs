//! File Explorer's name ordering, so `IMG_2` precedes `IMG_10`.
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path, ptr};

const NORM_IGNORECASE: u32 = 0x1;
const SORT_DIGITSASNUMBERS: u32 = 0x8;
const LCMAP_SORTKEY: u32 = 0x400;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LCMapStringEx(
        locale: *const u16,
        flags: u32,
        source: *const u16,
        source_len: i32,
        destination: *mut u8,
        destination_len: i32,
        version: *const std::ffi::c_void,
        reserved: *const std::ffi::c_void,
        sort_handle: isize,
    ) -> i32;
}

fn map(name: &[u16], destination: &mut [u8]) -> usize {
    let (Ok(name_len), Ok(destination_len)) =
        (i32::try_from(name.len()), i32::try_from(destination.len()))
    else {
        return 0;
    };
    // SAFETY: Both lengths describe live slices, and a null locale selects the user's.
    let written = unsafe {
        LCMapStringEx(
            ptr::null(),
            LCMAP_SORTKEY | SORT_DIGITSASNUMBERS | NORM_IGNORECASE,
            name.as_ptr(),
            name_len,
            if destination.is_empty() {
                ptr::null_mut()
            } else {
                destination.as_mut_ptr()
            },
            destination_len,
            ptr::null(),
            ptr::null(),
            0,
        )
    };
    usize::try_from(written).unwrap_or(0)
}

fn name_key(name: &OsStr) -> Vec<u8> {
    let name: Vec<u16> = name.encode_wide().collect();
    let mut key = vec![0; map(&name, &mut [])];
    let written = map(&name, &mut key);
    key.truncate(written);
    key
}

/// A key, not a comparator: an inconsistent comparison can panic `sort`, and panics abort.
pub fn key(path: &Path) -> Vec<u8> {
    name_key(path.file_name().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
        paths.sort_by_cached_key(|path| key(path));
        paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn numbers_sort_by_value_and_case_is_ignored() {
        assert_eq!(
            sorted(&[
                "IMG_10.jpg",
                "img_3.JPG",
                "IMG_2.jpg",
                "IMG_1.jpg",
                "IMG_100.jpg"
            ]),
            [
                "IMG_1.jpg",
                "IMG_2.jpg",
                "img_3.JPG",
                "IMG_10.jpg",
                "IMG_100.jpg"
            ]
        );
        assert_eq!(
            sorted(&["照片10.jpg", "照片2.jpg"]),
            ["照片2.jpg", "照片10.jpg"]
        );
    }

    #[test]
    fn only_the_file_name_decides() {
        assert_eq!(
            sorted(&[r"C:\z\IMG_2.jpg", r"C:\a\IMG_10.jpg"]),
            [r"C:\z\IMG_2.jpg", r"C:\a\IMG_10.jpg"]
        );
    }

    #[test]
    fn names_windows_cannot_map_still_produce_a_key() {
        // NTFS allows unpaired surrogates, which are not valid Unicode.
        let name = OsString::from_wide(&[0xD800, 0x31]);
        let _ = name_key(&name);
        assert!(name_key(OsStr::new("")).is_empty());
    }
}
