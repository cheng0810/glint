//! Reads the primary image's color description from HEIC/HEIF boxes. The codec bridge returns
//! pixels only, and a file can hold differently tagged items, such as its own thumbnail.
//! Only a photo's own tags count, or those of the first tile when it is a grid of tiles.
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

/// The first image a grid is built from. Some files tag only the tiles.
fn first_tile(iref: &[u8], item: u64) -> Option<u64> {
    let id_size = if *iref.first()? == 0 { 2 } else { 4 };
    Boxes(iref.get(4..)?).find_map(|(kind, mut references)| {
        if kind != b"dimg" || take(&mut references, id_size)? != item {
            return None;
        }
        take(&mut references, 2)?;
        take(&mut references, id_size)
    })
}

fn embedded_profile(colr: &[u8]) -> Option<ColorProfile> {
    let (kind, icc) = colr.split_at_checked(4)?;
    matches!(kind, b"prof" | b"rICC")
        .then(|| crate::color::parse(icc))
        .flatten()
}

/// PQ and HLG need tone mapping, without which a plain conversion is far too dark.
fn is_hdr(colr: &[u8]) -> bool {
    matches!(colr.get(6..8).and_then(number), Some(16 | 18))
}

fn coded_profile(colr: &[u8]) -> Option<ColorProfile> {
    let (kind, codes) = colr.split_at_checked(4)?;
    if kind != b"nclx" {
        return None;
    }
    const XYZ_PRIMARIES: u8 = 10;
    let code = |at: usize| u8::try_from(number(codes.get(at..at + 2)?)?).ok();
    let transfer_characteristics = match code(2)? {
        // These photos were prepared for a display, so their camera curves are not undone.
        1 | 6 | 11 | 12 | 13 | 14 | 15 => TransferCharacteristics::Srgb,
        exact @ (4 | 5 | 8) => TransferCharacteristics::try_from(exact).ok()?,
        _ => return None,
    };
    let primaries = code(0).filter(|primaries| *primaries != XYZ_PRIMARIES)?;
    let profile = ColorProfile::new_from_cicp(CicpProfile {
        color_primaries: CicpColorPrimaries::try_from(primaries).ok()?,
        transfer_characteristics,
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
    let colors_of = |item| -> Vec<&[u8]> {
        Boxes(properties)
            .filter(|(kind, _)| *kind == b"ipma")
            .find_map(|(_, ipma)| item_properties(ipma, item))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|index| list.get(index.checked_sub(1)?))
            .filter(|(kind, _)| *kind == b"colr")
            .map(|(_, payload)| *payload)
            .collect()
    };
    let mut colors = colors_of(item);
    if let Some(tile) = child(meta, b"iref").and_then(|iref| first_tile(iref, item)) {
        colors.extend(colors_of(tile));
    }
    // The photo's own tags come first, so a tile's code cannot override them.
    let coded = colors.iter().find(|colr| colr.starts_with(b"nclx"));
    if coded.is_some_and(|colr| is_hdr(colr)) {
        return None;
    }
    colors
        .iter()
        .find_map(|colr| embedded_profile(colr))
        .or_else(|| coded.and_then(|colr| coded_profile(colr)))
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
        file_with(properties, associations, &[])
    }

    fn file_with(
        properties: &[Vec<u8>],
        associations: &[(u16, &[u8])],
        references: &[u8],
    ) -> Vec<u8> {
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
            references,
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

    /// Item 1 refers to items 2 and 3.
    fn iref(kind: &[u8; 4]) -> Vec<u8> {
        let reference = boxed(kind, &[0, 1, 0, 2, 0, 2, 0, 3]);
        boxed(b"iref", &[&[0, 0, 0, 0][..], &reference].concat())
    }

    #[test]
    fn tile_references_are_read_for_the_right_item_at_either_width() {
        let narrow = [
            boxed(b"dimg", &[0, 8, 0, 1, 0, 6]),
            boxed(b"dimg", &[0, 1, 0, 3, 0, 7, 0, 5, 0, 4]),
        ]
        .concat();
        let narrow = [&[0, 0, 0, 0][..], &narrow].concat();
        assert_eq!(first_tile(&narrow, 1), Some(7));
        assert_eq!(first_tile(&narrow, 8), Some(6));
        assert_eq!(first_tile(&narrow, 2), None);
        let wide = boxed(b"dimg", &[0, 1, 0, 0, 0, 2, 0, 0, 0, 7, 0, 0, 0, 9]);
        let wide = [&[1, 0, 0, 0][..], &wide].concat();
        assert_eq!(first_tile(&wide, 65536), Some(7));
    }

    #[test]
    fn a_photos_own_code_beats_its_tiles() {
        let associations: [(u16, &[u8]); 2] = [(1, &[1]), (2, &[2])];
        let tagged = |own, tile| file_with(&[own, tile], &associations, &iref(b"dimg"));
        assert_eq!(
            shown(profile(&tagged(nclx(1, 13), nclx(12, 13)))),
            [200, 100, 100]
        );
        assert!(profile(&tagged(nclx(9, 16), nclx(12, 13))).is_none());
        assert!(profile(&tagged(nclx(10, 13), nclx(12, 13))).is_none());
    }

    #[test]
    fn hdr_codes_outrank_icc_profiles() {
        for transfer in [16, 18] {
            let properties = [nclx(9, transfer), icc(&ColorProfile::new_display_p3())];
            assert!(profile(&file(&properties, &[(1, &[1, 2])])).is_none());
        }
    }

    #[test]
    fn exact_transfer_codes_keep_their_own_curves() {
        // Expected values were calculated by hand from gamma 2.8 and linear light.
        for (transfer, expected) in [(5, [190, 76, 76]), (8, [229, 168, 168])] {
            let pixel = shown(profile(&file(&[nclx(1, transfer)], &[(1, &[1])])));
            assert!(
                pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                "{pixel:?}"
            );
        }
    }

    #[test]
    fn transfer_codes_are_used_or_ignored_as_intended() {
        let coded = |transfer| profile(&file(&[nclx(1, transfer)], &[(1, &[1])]));
        for transfer in [1, 4, 5, 6, 8, 11, 12, 13, 14, 15] {
            assert!(coded(transfer).is_some(), "{transfer}");
        }
        for transfer in [0, 2, 3, 7, 9, 10, 16, 17, 18, 19] {
            assert!(coded(transfer).is_none(), "{transfer}");
        }
    }

    #[test]
    fn a_grid_without_tags_uses_its_first_tile() {
        let properties = [boxed(b"ispe", &[0; 12]), nclx(12, 13), nclx(1, 13)];
        let associations: [(u16, &[u8]); 3] = [(1, &[1]), (2, &[2]), (3, &[3])];
        let grid = file_with(&properties, &associations, &iref(b"dimg"));
        assert!(is_display_p3(shown(profile(&grid))));
        let thumbnail = file_with(&properties, &associations, &iref(b"thmb"));
        assert!(profile(&thumbnail).is_none());
    }

    #[test]
    fn a_grid_prefers_a_tile_icc_profile_over_its_own_codes() {
        let properties = [nclx(1, 13), icc(&ColorProfile::new_display_p3())];
        let associations: [(u16, &[u8]); 2] = [(1, &[1]), (2, &[2])];
        let grid = file_with(&properties, &associations, &iref(b"dimg"));
        assert!(is_display_p3(shown(profile(&grid))));
    }

    #[test]
    fn hdr_and_meaningless_codes_leave_pixels_as_decoded() {
        for (primaries, transfer) in [(9, 16), (9, 18), (10, 13)] {
            assert!(profile(&file(&[nclx(primaries, transfer)], &[(1, &[1])])).is_none());
        }
    }

    #[test]
    fn camera_curves_are_treated_as_srgb() {
        for transfer in [1, 6, 11, 12, 14, 15] {
            assert_eq!(
                shown(profile(&file(&[nclx(1, transfer)], &[(1, &[1])]))),
                [200, 100, 100]
            );
        }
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
        let whole = file_with(
            &[nclx(12, 13), boxed(b"ispe", &[0; 12])],
            &[(1, &[1, 2, 9])],
            &iref(b"dimg"),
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
