//! Reads the primary image's color description from HEIC/HEIF boxes. The codec bridge returns
//! pixels only, and a file can hold differently tagged items, such as its own thumbnail.
use moxcms::{
    CicpColorPrimaries, CicpProfile, ColorProfile, MatrixCoefficients, TransferCharacteristics,
};

/// The boxes laid out in `data`, stopping at the first one that does not fit.
struct Boxes<'a>(&'a [u8]);

impl<'a> Iterator for Boxes<'a> {
    type Item = (&'a [u8], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let data = self.0;
        let declared = usize::try_from(number(data.get(..4)?)?).ok()?;
        let kind = data.get(4..8)?;
        let (header, size) = match declared {
            0 => (8, data.len()),
            1 => (16, usize::try_from(number(data.get(8..16)?)?).ok()?),
            size => (8, size),
        };
        let payload = data.get(header..size)?;
        self.0 = &data[size..];
        Some((kind, payload))
    }
}

/// A big-endian integer of up to eight bytes.
fn number(bytes: &[u8]) -> Option<u64> {
    (bytes.len() <= 8).then(|| {
        bytes
            .iter()
            .fold(0, |value, byte| value << 8 | u64::from(*byte))
    })
}

fn child<'a>(data: &'a [u8], wanted: &[u8]) -> Option<&'a [u8]> {
    Boxes(data).find_map(|(kind, payload)| (kind == wanted).then_some(payload))
}

/// Takes `size` bytes from the front of `data` as a number.
fn take(data: &mut &[u8], size: usize) -> Option<u64> {
    let (bytes, rest) = data.split_at_checked(size)?;
    *data = rest;
    number(bytes)
}

fn primary_item(pitm: &[u8]) -> Option<u64> {
    let size = if *pitm.first()? == 0 { 2 } else { 4 };
    number(pitm.get(4..4 + size)?)
}

/// The one-based property indexes `ipma` gives `item`.
fn item_properties(mut ipma: &[u8], item: u64) -> Option<Vec<usize>> {
    let id_size = if *ipma.first()? == 0 { 2 } else { 4 };
    let index_size = if ipma.get(3)? & 1 == 0 { 1 } else { 2 };
    let index_mask = (1 << (index_size * 8 - 1)) - 1;
    ipma = ipma.get(4..)?;
    for _ in 0..take(&mut ipma, 4)? {
        let id = take(&mut ipma, id_size)?;
        let count = take(&mut ipma, 1)?;
        let mut properties = Vec::new();
        for _ in 0..count {
            let index = take(&mut ipma, index_size)? & index_mask;
            properties.push(usize::try_from(index).ok()?);
        }
        if id == item {
            return Some(properties);
        }
    }
    None
}

fn embedded_profile(colr: &[u8]) -> Option<ColorProfile> {
    let (kind, icc) = colr.split_at_checked(4)?;
    matches!(kind, b"prof" | b"rICC")
        .then(|| ColorProfile::new_from_slice(icc).ok())
        .flatten()
}

fn coded_profile(colr: &[u8]) -> Option<ColorProfile> {
    let (kind, codes) = colr.split_at_checked(4)?;
    if kind != b"nclx" {
        return None;
    }
    let code = |at: usize| u8::try_from(number(codes.get(at..at + 2)?)?).ok();
    let profile = ColorProfile::new_from_cicp(CicpProfile {
        color_primaries: CicpColorPrimaries::try_from(code(0)?).ok()?,
        transfer_characteristics: TransferCharacteristics::try_from(code(2)?).ok()?,
        matrix_coefficients: MatrixCoefficients::try_from(code(4)?).ok()?,
        full_range: true,
    });
    // Undefined codes leave the curves unset: they say nothing, so pixels stay as decoded.
    profile.red_trc.is_some().then_some(profile)
}

/// An ICC profile wins over coded values, which only approximate it when both are present.
pub fn profile(file: &[u8]) -> Option<ColorProfile> {
    let meta = child(file, b"meta")?.get(4..)?;
    let item = primary_item(child(meta, b"pitm")?)?;
    let properties = child(meta, b"iprp")?;
    let list: Vec<_> = Boxes(child(properties, b"ipco")?).collect();
    let colors: Vec<&[u8]> = Boxes(properties)
        .filter(|(kind, _)| *kind == b"ipma")
        .find_map(|(_, ipma)| item_properties(ipma, item))?
        .into_iter()
        .filter_map(|index| list.get(index.checked_sub(1)?))
        .filter(|(kind, _)| *kind == b"colr")
        .map(|(_, payload)| *payload)
        .collect();
    colors
        .iter()
        .find_map(|colr| embedded_profile(colr))
        .or_else(|| colors.iter().find_map(|colr| coded_profile(colr)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::to_srgb;
    use image::{DynamicImage, Rgb, RgbImage};

    fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let size = u32::try_from(payload.len() + 8).unwrap();
        [&size.to_be_bytes()[..], kind, payload].concat()
    }

    fn nclx(primaries: u16, transfer: u16) -> Vec<u8> {
        let codes = [primaries, transfer, 6].map(u16::to_be_bytes).concat();
        boxed(b"colr", &[b"nclx", &codes[..], &[0x80]].concat())
    }

    fn icc(profile: &ColorProfile) -> Vec<u8> {
        boxed(
            b"colr",
            &[&b"prof"[..], &profile.encode().unwrap()].concat(),
        )
    }

    /// Item 1 is primary; `ipma` associates each item with one-based property indexes.
    fn file(properties: &[Vec<u8>], associations: &[(u16, &[u8])]) -> Vec<u8> {
        let mut ipma = vec![0, 0, 0, 0];
        ipma.extend(u32::try_from(associations.len()).unwrap().to_be_bytes());
        for (item, indexes) in associations {
            ipma.extend(item.to_be_bytes());
            ipma.push(u8::try_from(indexes.len()).unwrap());
            ipma.extend(*indexes);
        }
        let iprp = [boxed(b"ipco", &properties.concat()), boxed(b"ipma", &ipma)].concat();
        let meta = [
            &[0, 0, 0, 0][..],
            &boxed(b"pitm", &[0, 0, 0, 0, 0, 1]),
            &boxed(b"iprp", &iprp),
        ]
        .concat();
        [boxed(b"ftyp", b"heic"), boxed(b"meta", &meta)].concat()
    }

    fn shown(profile: Option<ColorProfile>) -> [u8; 3] {
        let image = DynamicImage::from(RgbImage::from_pixel(1, 1, Rgb([200, 100, 100])));
        to_srgb(image, profile.as_ref())
            .into_rgb8()
            .get_pixel(0, 0)
            .0
    }

    fn is_display_p3(pixel: [u8; 3]) -> bool {
        pixel
            .iter()
            .zip([215, 93, 97])
            .all(|(a, b)| a.abs_diff(b) <= 2)
    }

    #[test]
    fn coded_display_p3_is_recognized() {
        assert!(is_display_p3(shown(profile(&file(
            &[nclx(12, 13)],
            &[(1, &[1])]
        )))));
    }

    #[test]
    fn coded_srgb_changes_nothing_and_undefined_codes_are_ignored() {
        assert_eq!(
            shown(profile(&file(&[nclx(1, 13)], &[(1, &[1])]))),
            [200, 100, 100]
        );
        assert!(profile(&file(&[nclx(2, 13)], &[(1, &[1])])).is_none());
        assert!(profile(&file(&[nclx(12, 2)], &[(1, &[1])])).is_none());
    }

    #[test]
    fn icc_profiles_win_over_coded_values() {
        let properties = [nclx(1, 13), icc(&ColorProfile::new_display_p3())];
        assert!(is_display_p3(shown(profile(&file(
            &properties,
            &[(1, &[1, 2])]
        )))));
    }

    #[test]
    fn only_the_primary_image_counts() {
        let properties = [nclx(12, 13), boxed(b"ispe", &[0; 12])];
        assert!(profile(&file(&properties, &[(1, &[2]), (2, &[1])])).is_none());
    }

    #[test]
    fn wide_item_ids_and_property_indexes_are_read() {
        let mut ipma = vec![1, 0, 0, 1, 0, 0, 0, 2];
        ipma.extend([0, 0, 0, 9, 1, 0x80, 0x01]);
        ipma.extend([0, 1, 0, 0, 1, 0x80, 0x02]);
        assert_eq!(item_properties(&ipma, 9), Some(vec![1]));
        assert_eq!(item_properties(&ipma, 65536), Some(vec![2]));
        assert_eq!(item_properties(&ipma, 7), None);
    }

    #[test]
    fn damaged_files_have_no_profile_and_never_panic() {
        let whole = file(
            &[nclx(12, 13), boxed(b"ispe", &[0; 12])],
            &[(1, &[1, 2, 9])],
        );
        assert!(profile(&whole).is_some());
        for length in 0..whole.len() {
            let _ = profile(&whole[..length]);
        }
        for at in 0..whole.len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                let _ = profile(&damaged);
            }
        }
    }
}
