//! Carries a photo's EXIF over to an edited copy.
//!
//! A copy is upright, in sRGB and possibly cropped, so tags describing how the source was stored
//! would misdescribe it. Maker notes hold offsets that do not survive being moved, and the
//! preview would still show the unedited photo.
use crate::photo_info::read_exif;
use exif::{Context, Exif, Field, In, Tag, Value, experimental::Writer};
use std::{
    io::{Cursor, ErrorKind},
    path::Path,
};

const KEPT_TIFF_TAGS: [Tag; 10] = [
    Tag::ImageDescription,
    Tag::Make,
    Tag::Model,
    Tag::Software,
    Tag::DateTime,
    Tag::Artist,
    Tag::Copyright,
    Tag::XResolution,
    Tag::YResolution,
    Tag::ResolutionUnit,
];
const DROPPED_EXIF_TAGS: [Tag; 10] = [
    Tag::MakerNote,
    Tag::PixelXDimension,
    Tag::PixelYDimension,
    Tag::ColorSpace,
    Tag::Gamma,
    Tag::CompressedBitsPerPixel,
    Tag::ComponentsConfiguration,
    Tag::SubjectArea,
    Tag::SubjectLocation,
    Tag::ImageUniqueID,
];

fn kept(field: &Field) -> bool {
    if field.ifd_num != In::PRIMARY || matches!(field.value, Value::Unknown(..)) {
        return false;
    }
    match field.tag.context() {
        Context::Tiff => KEPT_TIFF_TAGS.contains(&field.tag),
        Context::Exif => !DROPPED_EXIF_TAGS.contains(&field.tag),
        Context::Gps => true,
        _ => false,
    }
}

fn rewrite(exif: &Exif, location: bool) -> Result<Option<Vec<u8>>, exif::Error> {
    let mut writer = Writer::new();
    let mut empty = true;
    let wanted = |field: &&Field| kept(field) && (location || field.tag.context() != Context::Gps);
    for field in exif.fields().filter(wanted) {
        writer.push_field(field);
        empty = false;
    }
    if empty {
        return Ok(None);
    }
    let mut bytes = Cursor::new(Vec::new());
    writer.write(&mut bytes, exif.little_endian())?;
    Ok(Some(bytes.into_inner()))
}

/// Whether a failed read only means that the search found no EXIF. Formats that cannot hold it
/// are unknown to the reader. PNG and JPEG are walked until the block turns up, so a file without
/// one ends in the read budget or in whatever follows the image, which decoders ignore. TIFF is
/// read whole first and WebP keeps EXIF after the image, so their budget says nothing about it.
fn nothing_found(error: &exif::Error, path: &Path) -> bool {
    match error {
        exif::Error::NotFound(_)
        | exif::Error::InvalidFormat(
            "Unknown image format" | "Broken PNG file" | "Broken JPEG file",
        ) => true,
        exif::Error::Io(error) if error.kind() == ErrorKind::QuotaExceeded => {
            !path.extension().is_some_and(|extension| {
                ["tif", "tiff", "webp"]
                    .iter()
                    .any(|name| extension.eq_ignore_ascii_case(name))
            })
        }
        _ => false,
    }
}

/// The EXIF block for a copy of `path`, or `None` when the photo has nothing to carry over.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, exif::Error> {
    read_block(path, true)
}

/// The same block without where the photo was taken.
pub(crate) fn read_without_location(path: &Path) -> Result<Option<Vec<u8>>, exif::Error> {
    read_block(path, false)
}

fn read_block(path: &Path, location: bool) -> Result<Option<Vec<u8>>, exif::Error> {
    match read_exif(path) {
        Ok(exif) => rewrite(&exif, location),
        Err(error) if nothing_found(&error, path) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{editing::save_copy, photo_info::fixture_exif};
    use image::{ImageDecoder, ImageReader, RgbaImage, metadata::Orientation};

    fn field(tag: Tag, ifd_num: In, value: Value) -> Field {
        Field {
            tag,
            ifd_num,
            value,
        }
    }

    fn encoded(fields: &[Field], preview: Option<&[u8]>) -> Vec<u8> {
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        if let Some(preview) = preview {
            writer.set_jpeg(preview, In::THUMBNAIL);
        }
        let mut bytes = Cursor::new(Vec::new());
        writer.write(&mut bytes, true).unwrap();
        bytes.into_inner()
    }

    fn parsed(bytes: Vec<u8>) -> Exif {
        exif::Reader::new().read_raw(bytes).unwrap()
    }

    fn ascii(text: &str) -> Value {
        Value::Ascii(vec![text.as_bytes().to_vec()])
    }

    #[test]
    fn copies_keep_the_description_and_drop_what_no_longer_applies() {
        let latitude = Value::Rational(vec![(25, 1).into(), (2, 1).into(), (0, 1).into()]);
        let fields = [
            field(Tag::Make, In::PRIMARY, ascii("Maker")),
            field(Tag::Orientation, In::PRIMARY, Value::Short(vec![6])),
            field(Tag::ImageWidth, In::PRIMARY, Value::Long(vec![4000])),
            field(
                Tag::DateTimeOriginal,
                In::PRIMARY,
                ascii("2026:11:07 10:00:00"),
            ),
            field(Tag::PixelXDimension, In::PRIMARY, Value::Long(vec![4000])),
            field(Tag::ColorSpace, In::PRIMARY, Value::Short(vec![0xffff])),
            field(Tag::MakerNote, In::PRIMARY, Value::Undefined(vec![1, 2], 0)),
            field(
                Tag::SubjectArea,
                In::PRIMARY,
                Value::Short(vec![2000, 1500]),
            ),
            field(Tag::ImageUniqueID, In::PRIMARY, ascii("0123")),
            field(Tag::GPSLatitude, In::PRIMARY, latitude),
            field(Tag::InteroperabilityIndex, In::PRIMARY, ascii("R03")),
            field(Tag::Make, In::THUMBNAIL, ascii("Preview")),
        ];
        let source = parsed(encoded(&fields, Some(b"\xff\xd8\xff\xd9")));
        let copy = parsed(rewrite(&source, true).unwrap().unwrap());
        for tag in [Tag::Make, Tag::DateTimeOriginal, Tag::GPSLatitude] {
            assert!(copy.get_field(tag, In::PRIMARY).is_some(), "{tag}");
        }
        for tag in [
            Tag::Orientation,
            Tag::ImageWidth,
            Tag::PixelXDimension,
            Tag::ColorSpace,
            Tag::MakerNote,
            Tag::SubjectArea,
            Tag::ImageUniqueID,
            Tag::InteroperabilityIndex,
        ] {
            assert!(copy.get_field(tag, In::PRIMARY).is_none(), "{tag}");
        }
        assert!(copy.fields().all(|field| field.ifd_num == In::PRIMARY));

        let copy = parsed(rewrite(&source, false).unwrap().unwrap());
        assert!(copy.get_field(Tag::DateTimeOriginal, In::PRIMARY).is_some());
        assert!(
            copy.fields()
                .all(|field| field.tag.context() != Context::Gps)
        );
    }

    #[test]
    fn a_field_of_an_unknown_type_does_not_cost_the_rest() {
        let mut bytes = fixture_exif();
        bytes[12..14].copy_from_slice(&99u16.to_le_bytes());
        let copy = parsed(rewrite(&parsed(bytes), true).unwrap().unwrap());
        assert!(copy.get_field(Tag::Make, In::PRIMARY).is_none());
        assert!(copy.get_field(Tag::Model, In::PRIMARY).is_some());
    }

    #[test]
    fn nothing_is_written_when_only_storage_tags_exist() {
        let fields = [field(Tag::Orientation, In::PRIMARY, Value::Short(vec![6]))];
        assert!(
            rewrite(&parsed(encoded(&fields, None)), true)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn saved_copies_carry_it_and_are_not_turned_again() {
        let exif = rewrite(&parsed(fixture_exif()), true).unwrap().unwrap();
        let image = RgbaImage::new(8, 4);
        for extension in ["jpg", "png"] {
            let path = std::path::PathBuf::from("test-output")
                .join(format!("exif-copy-{}.{extension}", std::process::id()));
            std::fs::create_dir_all("test-output").unwrap();
            assert!(save_copy(image.clone(), &path, Some(&exif)).unwrap());
            let copied = read_exif(&path);
            let mut decoder = ImageReader::open(&path)
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .into_decoder()
                .unwrap();
            let orientation = decoder.orientation().unwrap();
            std::fs::remove_file(&path).unwrap();
            let copied = copied.unwrap();
            assert!(copied.get_field(Tag::Model, In::PRIMARY).is_some());
            assert!(copied.get_field(Tag::LensModel, In::PRIMARY).is_some());
            assert_eq!(orientation, Orientation::NoTransforms);
        }
    }

    #[test]
    fn a_block_too_large_for_jpeg_is_left_out_but_png_takes_it() {
        let comment = Value::Undefined(vec![b'x'; 70_000], 0);
        let fields = [field(Tag::UserComment, In::PRIMARY, comment)];
        let exif = encoded(&fields, None);
        let image = RgbaImage::new(8, 4);
        let path = |extension: &str| {
            std::path::PathBuf::from("test-output")
                .join(format!("exif-large-{}.{extension}", std::process::id()))
        };
        std::fs::create_dir_all("test-output").unwrap();
        assert!(!save_copy(image.clone(), &path("jpg"), Some(&exif)).unwrap());
        let decoded = image::open(path("jpg"));
        std::fs::remove_file(path("jpg")).unwrap();
        assert_eq!(decoded.unwrap().width(), 8);
        assert!(save_copy(image, &path("png"), Some(&exif)).unwrap());
        std::fs::remove_file(path("png")).unwrap();
    }

    #[test]
    fn a_search_that_runs_out_is_not_lost_exif() {
        let folder = std::path::PathBuf::from("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let mut png = Vec::new();
        RgbaImage::new(2, 2)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png.push(b'\n');
        let mut jpeg = Vec::new();
        image::RgbImage::new(2, 2)
            .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        jpeg.truncate(jpeg.len() - 2);
        for (name, bytes) in [("png", png), ("jpg", jpeg)] {
            let path = folder.join(format!("exif-walk-{}.{name}", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            let result = read(&path);
            std::fs::remove_file(&path).unwrap();
            assert!(result.unwrap().is_none(), "{name}");
        }
        let budget = || exif::Error::Io(ErrorKind::QuotaExceeded.into());
        assert!(nothing_found(&budget(), Path::new("large.JPG")));
        assert!(!nothing_found(&budget(), Path::new("large.TIF")));
        assert!(!nothing_found(&budget(), Path::new("large.webp")));
    }

    #[test]
    fn a_large_png_without_exif_uses_up_the_budget_quietly() {
        let mut png = Vec::new();
        RgbaImage::new(2, 2)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let end = png.split_off(png.len() - 12);
        let size = 65 * 1024 * 1024;
        png.extend_from_slice(&(size as u32).to_be_bytes());
        png.extend_from_slice(b"abCd");
        png.resize(png.len() + size + 4, 0);
        png.extend_from_slice(&end);
        std::fs::create_dir_all("test-output").unwrap();
        let path = std::path::PathBuf::from("test-output")
            .join(format!("exif-budget-{}.png", std::process::id()));
        std::fs::write(&path, png).unwrap();
        let result = read(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn read_failures_and_a_cut_webp_are_reported() {
        assert!(read(Path::new("test-output/exif-missing.png")).is_err());
        let path = std::path::PathBuf::from("test-output")
            .join(format!("exif-cut-{}.webp", std::process::id()));
        std::fs::create_dir_all("test-output").unwrap();
        let mut webp = b"RIFF\x40\0\0\0WEBPEXIF\x30\0\0\0".to_vec();
        webp.extend_from_slice(b"II*\0");
        std::fs::write(&path, webp).unwrap();
        let result = read(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn formats_without_exif_have_nothing_to_lose_but_damage_is_reported() {
        let folder = std::path::PathBuf::from("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let bmp = folder.join(format!("exif-none-{}.bmp", std::process::id()));
        RgbaImage::new(2, 2).save(&bmp).unwrap();
        let plain = read(&bmp);
        std::fs::remove_file(&bmp).unwrap();
        assert!(plain.unwrap().is_none());

        let damaged = folder.join(format!("exif-damaged-{}.jpg", std::process::id()));
        let mut bytes = b"\xff\xd8\xff\xe1\x00\x10Exif\0\0II\x2a\x00".to_vec();
        bytes.extend_from_slice(&[0xff; 6]);
        bytes.extend_from_slice(b"\xff\xd9");
        std::fs::write(&damaged, bytes).unwrap();
        let result = read(&damaged);
        std::fs::remove_file(&damaged).unwrap();
        assert!(result.is_err());
    }
}
