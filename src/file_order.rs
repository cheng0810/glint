//! The order of photos: File Explorer's name ordering, so `IMG_2` precedes `IMG_10`, or by
//! date or size, each in both directions.
use crate::window_state::settings_file;
use std::{
    ffi::OsStr,
    fs::{DirEntry, Metadata},
    path::Path,
    sync::atomic::{AtomicU8, Ordering},
    time::SystemTime,
};
#[cfg(windows)]
use std::{os::windows::ffi::OsStrExt, ptr};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Name,
    Newest,
    Largest,
    NameReversed,
    Oldest,
    Smallest,
}

/// The second three are the first three the other way round, which the settings rely on.
const ORDERS: [(Order, &str); 6] = [
    (Order::Name, "name"),
    (Order::Newest, "newest"),
    (Order::Largest, "largest"),
    (Order::NameReversed, "name-reversed"),
    (Order::Oldest, "oldest"),
    (Order::Smallest, "smallest"),
];
const UNREAD: u8 = u8::MAX;
static CURRENT: AtomicU8 = AtomicU8::new(UNREAD);

/// The chosen order. The first call reads a small file, so nothing calls it before the
/// photo is on its way.
pub fn current() -> Order {
    let mut index = CURRENT.load(Ordering::Relaxed);
    if index == UNREAD {
        let saved = if cfg!(test) {
            None
        } else {
            settings_file("sort.txt").and_then(|file| std::fs::read_to_string(file).ok())
        };
        index = saved.map_or(0, |saved| parse(&saved)) as u8;
        // A choice made meanwhile stands.
        if let Err(chosen) =
            CURRENT.compare_exchange(UNREAD, index, Ordering::Relaxed, Ordering::Relaxed)
        {
            index = chosen;
        }
    }
    ORDERS[usize::from(index)].0
}

fn parse(saved: &str) -> usize {
    let saved = saved.trim();
    let known = ORDERS.iter().position(|(_, name)| *name == saved);
    known.unwrap_or(0)
}

/// Returns whether `index` names an order other than the current one.
pub fn choose(index: i32) -> bool {
    let Ok(index) = u8::try_from(index) else {
        return false;
    };
    usize::from(index) < ORDERS.len() && CURRENT.swap(index, Ordering::Relaxed) != index
}

pub fn save() {
    let Some(file) = settings_file("sort.txt") else {
        return;
    };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let index = current() as usize;
    let _ = std::fs::write(file, ORDERS[index].1);
}

/// What comes before the name. Listing a folder already returns these, so no file is opened.
pub fn rank(order: Order, entry: &DirEntry) -> u64 {
    let value = |of: fn(&Metadata) -> u64| entry.metadata().map_or(0, |data| of(&data));
    match order {
        Order::Name | Order::NameReversed => 0,
        Order::Newest => u64::MAX - value(modified),
        Order::Largest => u64::MAX - value(Metadata::len),
        Order::Oldest => value(modified),
        Order::Smallest => value(Metadata::len),
    }
}

fn modified(data: &Metadata) -> u64 {
    data.modified()
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos() as u64)
}

#[cfg(windows)]
const NORM_IGNORECASE: u32 = 0x1;
#[cfg(windows)]
const SORT_DIGITSASNUMBERS: u32 = 0x8;
#[cfg(windows)]
const LCMAP_SORTKEY: u32 = 0x400;

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
fn name_key(name: &OsStr) -> Vec<u8> {
    let name: Vec<u16> = name.encode_wide().collect();
    let mut key = vec![0; map(&name, &mut [])];
    let written = map(&name, &mut key);
    key.truncate(written);
    key
}

/// Digits count as a number: how many there are comes first. Names that differ in case alone keep
/// one order, because Linux lists a folder in any.
#[cfg(target_os = "linux")]
fn name_key(name: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    let text = name.to_string_lossy();
    let mut key = Vec::with_capacity(text.len() * 2 + 8);
    let mut rest = &*text;
    while let Some(first) = rest.chars().next() {
        if first.is_ascii_digit() {
            let end = rest.find(|c: char| !c.is_ascii_digit());
            let (digits, after) = rest.split_at(end.unwrap_or(rest.len()));
            let digits = digits.trim_start_matches('0');
            // In the place digits have among the other letters. File names have 255 at most.
            key.extend([b'0', digits.len().min(255) as u8]);
            key.extend(digits.bytes());
            rest = after;
        } else {
            let mut letter = [0; 4];
            for lower in first.to_lowercase() {
                key.extend(lower.encode_utf8(&mut letter).bytes());
            }
            rest = &rest[first.len_utf8()..];
        }
    }
    key.push(0);
    key.extend(name.as_bytes());
    key
}

/// A key, not a comparator: an inconsistent comparison can panic `sort`, and panics abort.
pub fn key(path: &Path) -> Vec<u8> {
    name_key(path.file_name().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
    fn unknown_saved_orders_mean_by_name() {
        assert_eq!(ORDERS[parse("largest\n")].0, Order::Largest);
        assert_eq!(parse("newest"), Order::Newest as usize);
        assert_eq!(parse(""), Order::Name as usize);
        assert_eq!(parse("sideways"), Order::Name as usize);
        for (index, (order, name)) in ORDERS.iter().enumerate() {
            assert_eq!((*order as usize, parse(name)), (index, index));
        }
    }

    #[test]
    fn only_the_file_name_decides() {
        assert_eq!(
            sorted(&["/z/IMG_2.jpg", "/a/IMG_10.jpg"]),
            ["/z/IMG_2.jpg", "/a/IMG_10.jpg"]
        );
    }

    #[test]
    #[cfg(windows)]
    fn names_windows_cannot_map_still_produce_a_key() {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        // NTFS allows unpaired surrogates, which are not valid Unicode.
        let name = OsString::from_wide(&[0xD800, 0x31]);
        let _ = name_key(&name);
        assert!(name_key(OsStr::new("")).is_empty());
    }
}
