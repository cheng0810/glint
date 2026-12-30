//! The order of names, as a key of bytes.
use std::ffi::OsStr;

/// Digits count as a number: how many there are comes first. Names that differ in case alone keep
/// one order, because Linux lists a folder in any.
pub(crate) fn name_key(name: &OsStr) -> Vec<u8> {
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
