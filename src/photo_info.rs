//! File facts and EXIF reading. The details worker starts when the panel first opens.
use crate::{Event, Events};
use chrono::{DateTime, Local};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::SystemTime,
};

#[cfg(feature = "self-test")]
pub(crate) static EXIF_READS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[derive(Clone, Debug)]
pub(crate) struct Basic {
    pub format: String,
    pub bytes: Option<u64>,
    modified: Option<SystemTime>,
}
impl Basic {
    pub fn read(path: &Path) -> Self {
        let metadata = path.metadata().ok();
        let format = crate::formats::name(path)
            .unwrap_or(crate::lang::tr(
                crate::lang::tr("未知格式", "Unknown format"),
                "Unknown format",
            ))
            .to_string();
        Self {
            format,
            bytes: metadata.as_ref().map(|m| m.len()),
            modified: metadata.and_then(|m| m.modified().ok()),
        }
    }
    pub fn unchanged_since(&self, earlier: &Self) -> bool {
        self.bytes == earlier.bytes && self.modified == earlier.modified
    }
    pub fn summary(&self, width: u32, height: u32) -> String {
        let mut result = format!("{} · {width} × {height}", self.format);
        if let Some(bytes) = self.bytes {
            result.push_str(&format!(" · {}", size_label(bytes)));
        }
        result
    }
}

pub(crate) fn display_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(&value).to_owned()
    }
}

pub(crate) fn size_label(bytes: u64) -> String {
    for (divisor, unit) in [(1_000_000_000, "GB"), (1_000_000, "MB"), (1_000, "kB")] {
        if bytes >= divisor {
            return format!("{:.1} {unit}", bytes as f64 / divisor as f64);
        }
    }
    format!("{bytes} B")
}

#[derive(Debug)]
pub(crate) struct Details {
    pub rows: Vec<(String, String)>,
    pub notice: String,
}

// Count actual bytes read, including buffered reads. Seeking never restores the budget.
struct ReadBudget<R> {
    inner: R,
    remaining: usize,
}
impl<R: Read> Read for ReadBudget<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.remaining == 0 {
            return Err(io::Error::new(
                io::ErrorKind::QuotaExceeded,
                crate::lang::tr(
                    "EXIF 讀取超過 64 MiB 額度",
                    "EXIF is past the 64 MiB read limit",
                ),
            ));
        }
        let length = buffer.len().min(self.remaining);
        let count = self.inner.read(&mut buffer[..length])?;
        self.remaining -= count;
        Ok(count)
    }
}
impl<R: Seek> Seek for ReadBudget<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}

pub(crate) fn read_exif(path: &Path) -> Result<exif::Exif, exif::Error> {
    let reader = ReadBudget {
        inner: File::open(path)?,
        remaining: 64 * 1024 * 1024,
    };
    exif::Reader::new().read_from_container(&mut BufReader::new(reader))
}

pub(crate) fn read_details(path: &Path, dimensions: Option<(u32, u32)>) -> Details {
    let basic = Basic::read(path);
    let mut rows = vec![
        (
            crate::lang::tr("檔名", "File name").into(),
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ),
        (crate::lang::tr("格式", "Format").into(), basic.format),
    ];
    if let Some((width, height)) = dimensions {
        rows.push((
            crate::lang::tr("影像尺寸", "Dimensions").into(),
            crate::say!("{width} × {height} 像素", "{width} × {height} pixels"),
        ));
    }
    if let Some(bytes) = basic.bytes {
        rows.push((
            crate::lang::tr("檔案大小", "File size").into(),
            crate::say!(
                "{}（{bytes} 位元組）",
                "{} ({bytes} bytes)",
                size_label(bytes)
            ),
        ));
    }
    if let Some(modified) = basic.modified {
        let local: DateTime<Local> = modified.into();
        rows.push((
            crate::lang::tr("修改時間", "Modified").into(),
            local.format("%Y-%m-%d %H:%M:%S %:z").to_string(),
        ));
    }
    #[cfg(feature = "self-test")]
    EXIF_READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let notice = match read_exif(path) {
        Ok(exif) => {
            let before = rows.len();
            for (tag, label) in [
                (
                    exif::Tag::DateTimeOriginal,
                    crate::lang::tr("拍攝時間", "Taken"),
                ),
                (
                    exif::Tag::OffsetTimeOriginal,
                    crate::lang::tr("拍攝時區", "Time zone"),
                ),
                (exif::Tag::Make, crate::lang::tr("相機廠牌", "Camera maker")),
                (
                    exif::Tag::Model,
                    crate::lang::tr("相機型號", "Camera model"),
                ),
                (exif::Tag::LensModel, crate::lang::tr("鏡頭", "Lens")),
                (exif::Tag::PhotographicSensitivity, "ISO"),
                (exif::Tag::FNumber, crate::lang::tr("光圈", "Aperture")),
                (
                    exif::Tag::ExposureTime,
                    crate::lang::tr("快門", "Shutter speed"),
                ),
                (
                    exif::Tag::FocalLength,
                    crate::lang::tr("焦距", "Focal length"),
                ),
            ] {
                if let Some(field) = exif.get_field(tag, exif::In::PRIMARY) {
                    let value = match &field.value {
                        exif::Value::Ascii(values) if tag != exif::Tag::DateTimeOriginal => values
                            .first()
                            .map(|v| {
                                String::from_utf8_lossy(&v[..v.len().min(512)])
                                    .trim_matches(char::from(0))
                                    .trim()
                                    .to_owned()
                            })
                            .unwrap_or_default(),
                        _ => field.display_value().with_unit(&exif).to_string(),
                    };
                    if !value.is_empty() {
                        rows.push((label.into(), value));
                    }
                }
            }
            if rows.len() == before {
                crate::lang::tr("EXIF 未提供拍攝資訊", "The EXIF has no camera settings").into()
            } else {
                String::new()
            }
        }
        Err(exif::Error::NotFound(_)) => {
            crate::lang::tr("檔案未提供 EXIF 拍攝資訊", "The file has no EXIF").into()
        }
        Err(error) => crate::say!(
            "無法讀取拍攝資訊：{error}",
            "Unable to read the EXIF: {error}"
        ),
    };
    Details { rows, notice }
}

/// Walks JPEG segments to the frame header, returning its EXIF block and dimensions.
/// Stopping there leaves the image data unread, whatever the size of the file.
fn jpeg_headers<R: Read + Seek>(reader: &mut R) -> Option<(Vec<u8>, (u32, u32))> {
    const EXIF_PREFIX: &[u8] = b"Exif\0\0";
    let mut pair = [0_u8; 2];
    reader.read_exact(&mut pair).ok()?;
    if pair != [0xFF, 0xD8] {
        return None;
    }
    let mut exif = None;
    loop {
        reader.read_exact(&mut pair).ok()?;
        if pair[0] != 0xFF {
            return None;
        }
        let mut marker = pair[1];
        while marker == 0xFF {
            let mut fill = [0_u8; 1];
            reader.read_exact(&mut fill).ok()?;
            marker = fill[0];
        }
        match marker {
            0x01 | 0xD0..=0xD7 => continue,
            0xD8..=0xDA => return None,
            _ => {}
        }
        reader.read_exact(&mut pair).ok()?;
        let length = usize::from(u16::from_be_bytes(pair)).checked_sub(2)?;
        match marker {
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let mut frame = [0_u8; 5];
                reader.read_exact(&mut frame).ok()?;
                let height = u16::from_be_bytes([frame[1], frame[2]]);
                let width = u16::from_be_bytes([frame[3], frame[4]]);
                if width == 0 || height == 0 {
                    return None;
                }
                return Some((exif?, (u32::from(width), u32::from(height))));
            }
            0xE1 if exif.is_none() => {
                let mut segment = vec![0; length];
                reader.read_exact(&mut segment).ok()?;
                if segment.starts_with(EXIF_PREFIX) {
                    exif = Some(segment.split_off(EXIF_PREFIX.len()));
                }
            }
            _ => reader.seek_relative(length as i64).ok()?,
        }
    }
}

/// Cameras store a 4:3 preview whatever the photo's shape and fill the rest with black bars.
/// Returns the part between them, or nothing when what lies outside is not black.
fn without_bars(
    preview: &image::DynamicImage,
    (photo_width, photo_height): (u32, u32),
) -> Option<image::DynamicImage> {
    const BLACK: u8 = 32;
    let (width, height) = (preview.width(), preview.height());
    let scale = (f64::from(width) / f64::from(photo_width))
        .min(f64::from(height) / f64::from(photo_height));
    // Rounded up, so no bar is left along the edge.
    let bar = |edge: u32, photo: u32| {
        let bar = (f64::from(edge) - f64::from(photo) * scale) / 2.;
        if bar < 1. { 0 } else { bar.ceil() as u32 }
    };
    let (left, top) = (bar(width, photo_width), bar(height, photo_height));
    let (inner_width, inner_height) = (
        width.checked_sub(2 * left).filter(|edge| *edge > 0)?,
        height.checked_sub(2 * top).filter(|edge| *edge > 0)?,
    );
    if left + top == 0 {
        return None;
    }
    // The innermost row of a bar may already show some of the photo.
    let outside =
        |x: u32, y: u32| x + 1 < left || x > width - left || y + 1 < top || y > height - top;
    let black = preview
        .to_rgb8()
        .enumerate_pixels()
        .filter(|(x, y, _)| outside(*x, *y))
        .all(|(_, _, pixel)| pixel.0.iter().all(|channel| *channel <= BLACK));
    black.then(|| preview.crop_imm(left, top, inner_width, inner_height))
}

/// Reads the preview a camera stored in a JPEG, avoiding a full decode of the photo.
/// Returns nothing when the preview is absent, too small or framed differently from the photo.
/// The size is the photo's own, upright like the preview.
pub(crate) fn embedded_preview(
    path: &Path,
    min_edge: u32,
) -> Option<(image::DynamicImage, (u32, u32))> {
    const MAX_BYTES: usize = 1024 * 1024;
    const MAX_ASPECT_DIFFERENCE_PERCENT: u64 = 2;
    if crate::formats::name(path) != Some("JPEG") {
        return None;
    }
    let mut reader = BufReader::new(ReadBudget {
        inner: File::open(path).ok()?,
        remaining: 64 * 1024 * 1024,
    });
    let (exif, (photo_width, photo_height)) = jpeg_headers(&mut reader)?;
    let exif = exif::Reader::new().read_raw(exif).ok()?;
    let number = |tag, ifd| exif.get_field(tag, ifd)?.value.get_uint(0);
    let start = number(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL)? as usize;
    let length = number(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL)? as usize;
    if length > MAX_BYTES {
        return None;
    }
    let bytes = exif.buf().get(start..start.checked_add(length)?)?;
    let mut reader =
        image::ImageReader::with_format(io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let mut thumbnail = reader.decode().ok()?;
    // Compared before rotation: both images are stored in the same orientation.
    let mut size = (photo_width, photo_height);
    if let Some(inner) = without_bars(&thumbnail, size) {
        thumbnail = inner;
    }
    let (width, height) = (u64::from(thumbnail.width()), u64::from(thumbnail.height()));
    if width.max(height) < u64::from(min_edge) {
        return None;
    }
    let (photo_width, photo_height) = (u64::from(photo_width), u64::from(photo_height));
    let difference = (width * photo_height).abs_diff(height * photo_width);
    if difference * 100 > height * photo_width * MAX_ASPECT_DIFFERENCE_PERCENT {
        return None;
    }
    if let Some(orientation) = number(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|value| u8::try_from(value).ok())
        .and_then(image::metadata::Orientation::from_exif)
    {
        thumbnail.apply_orientation(orientation);
        if orientation.to_exif() >= 5 {
            size = (size.1, size.0);
        }
    }
    Some((thumbnail, size))
}

pub(crate) struct Request {
    pub id: u64,
    pub selection: u64,
    pub path: PathBuf,
    pub dimensions: Option<(u32, u32)>,
}
#[derive(Default)]
struct Queue {
    closed: bool,
    job: Option<Request>,
}
pub(crate) struct Worker {
    pending: Arc<(Mutex<Queue>, Condvar)>,
}
impl Worker {
    pub fn new(tx: Events) -> Self {
        let pending = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let queue = pending.clone();
        std::thread::spawn(move || {
            loop {
                let job = {
                    let mut guard = queue.0.lock().unwrap();
                    while !guard.closed && guard.job.is_none() {
                        guard = queue.1.wait(guard).unwrap();
                    }
                    if guard.closed {
                        return;
                    }
                    guard.job.take().unwrap()
                };
                let details = read_details(&job.path, job.dimensions);
                if tx
                    .send(Event::Info(job.id, job.selection, details))
                    .is_err()
                {
                    return;
                }
            }
        });
        Self { pending }
    }
    pub fn request(&self, job: Request) {
        self.pending.0.lock().unwrap().job = Some(job);
        self.pending.1.notify_one();
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.pending.0.lock().unwrap().closed = true;
        self.pending.1.notify_one();
    }
}

#[cfg(any(test, feature = "self-test"))]
pub(crate) fn fixture_exif() -> Vec<u8> {
    fn entry(data: &mut Vec<u8>, at: usize, tag: u16, kind: u16, count: u32, value: &[u8]) {
        data[at..at + 2].copy_from_slice(&tag.to_le_bytes());
        data[at + 2..at + 4].copy_from_slice(&kind.to_le_bytes());
        data[at + 4..at + 8].copy_from_slice(&count.to_le_bytes());
        if value.len() <= 4 {
            data[at + 8..at + 8 + value.len()].copy_from_slice(value);
        } else {
            let offset = data.len() as u32;
            data[at + 8..at + 12].copy_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(value);
        }
    }
    let mut data = vec![0; 116];
    data[..8].copy_from_slice(b"II\x2a\x00\x08\x00\x00\x00");
    data[8..10].copy_from_slice(&3u16.to_le_bytes());
    entry(&mut data, 10, 0x010f, 2, 10, b"Test Make\0");
    entry(&mut data, 22, 0x0110, 2, 12, b"Test Camera\0");
    entry(&mut data, 34, 0x8769, 4, 1, &50u32.to_le_bytes());
    data[50..52].copy_from_slice(&5u16.to_le_bytes());
    entry(&mut data, 52, 0x9003, 2, 20, b"2026:11:03 10:20:30\0");
    entry(&mut data, 64, 0xa434, 2, 10, b"Test Lens\0");
    entry(&mut data, 76, 0x8827, 3, 1, &200u16.to_le_bytes());
    entry(
        &mut data,
        88,
        0x829d,
        5,
        1,
        &[28u32.to_le_bytes(), 10u32.to_le_bytes()].concat(),
    );
    entry(
        &mut data,
        100,
        0x829a,
        5,
        1,
        &[1u32.to_le_bytes(), 125u32.to_le_bytes()].concat(),
    );
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(width: u32, height: u32, red: u8, exif: Option<Vec<u8>>) -> Vec<u8> {
        use image::ImageEncoder;
        let pixels: Vec<u8> = [red, 40, 200]
            .into_iter()
            .cycle()
            .take((width * height * 3) as usize)
            .collect();
        let mut output = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut output);
        if let Some(exif) = exif {
            encoder.set_exif_metadata(exif).unwrap();
        }
        encoder
            .write_image(&pixels, width, height, image::ExtendedColorType::Rgb8)
            .unwrap();
        output
    }

    fn exif_with_thumbnail(thumbnail: &[u8], orientation: u16) -> Vec<u8> {
        let field = exif::Field {
            tag: exif::Tag::Orientation,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Short(vec![orientation]),
        };
        let mut writer = exif::experimental::Writer::new();
        writer.push_field(&field);
        writer.set_jpeg(thumbnail, exif::In::THUMBNAIL);
        let mut output = io::Cursor::new(Vec::new());
        writer.write(&mut output, false).unwrap();
        output.into_inner()
    }

    #[test]
    fn jpeg_headers_read_valid_segments_and_refuse_malformed_ones() {
        let parse = |bytes: &[u8]| jpeg_headers(&mut io::Cursor::new(bytes));
        let exif: &[u8] = b"\xFF\xE1\x00\x09Exif\0\0x";
        let frame: &[u8] = b"\xFF\xC0\x00\x0B\x08\x00\xC8\x01\x2C";
        let file = |parts: &[&[u8]]| [&[0xFF, 0xD8], parts.concat().as_slice()].concat();

        let found = parse(&file(&[exif, frame])).unwrap();
        assert_eq!(found, (b"x".to_vec(), (300, 200)));
        let other = b"\xFF\xE0\x00\x04ab".as_slice();
        let padded = b"\xFF\xFF\xE2\x00\x03c".as_slice();
        assert!(parse(&file(&[other, padded, exif, frame])).is_some());

        for (name, bytes) in [
            ("not a JPEG", b"PNG".to_vec()),
            ("empty", Vec::new()),
            ("no EXIF", file(&[frame])),
            ("EXIF after the frame", file(&[frame, exif])),
            ("scan before the frame", file(&[exif, b"\xFF\xDA\x00\x02"])),
            ("truncated frame", file(&[exif, &frame[..6]])),
            ("segment past the end", file(&[b"\xFF\xE0\xFF\xFF"])),
            (
                "length under two",
                file(&[b"\xFF\xE0\x00\x01", exif, frame]),
            ),
            ("marker out of sync", file(&[b"\x00\x00", exif, frame])),
            (
                "zero width",
                file(&[exif, b"\xFF\xC0\x00\x0B\x08\x00\xC8\x00\x00"]),
            ),
        ] {
            assert!(parse(&bytes).is_none(), "{name}");
        }
    }

    #[test]
    fn embedded_thumbnails_match_the_photo_or_are_refused() {
        let root = PathBuf::from(format!(".codex/tmp/thumbnail-tests-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let read = |name: &str, bytes: Vec<u8>| {
            let path = root.join(name);
            std::fs::write(&path, bytes).unwrap();
            embedded_preview(&path, 144).map(|(image, size)| (image.into_rgb8(), size))
        };
        let preview = jpeg(150, 100, 250, None);

        let (image, size) = read(
            "upright.jpg",
            jpeg(300, 200, 10, Some(exif_with_thumbnail(&preview, 1))),
        )
        .expect("a matching preview must be used");
        assert_eq!((image.dimensions(), size), ((150, 100), (300, 200)));
        assert!(
            image.get_pixel(75, 50)[0] > 200,
            "the preview, not the photo"
        );

        let (rotated, size) = read(
            "rotated.jpg",
            jpeg(300, 200, 10, Some(exif_with_thumbnail(&preview, 6))),
        )
        .expect("a rotated photo keeps its preview");
        assert_eq!((rotated.dimensions(), size), ((100, 150), (200, 300)));

        let photo = jpeg(300, 200, 10, Some(exif_with_thumbnail(&preview, 1)));
        let scan = photo
            .windows(2)
            .rposition(|pair| pair == [0xFF, 0xDA])
            .unwrap();
        assert!(
            read("headers-only.jpg", photo[..scan].to_vec()).is_some(),
            "image data must not be needed"
        );

        let barred = |bar: u8| {
            let mut pixels = image::RgbImage::from_pixel(160, 120, image::Rgb([bar; 3]));
            let inner = image::RgbImage::from_pixel(160, 107, image::Rgb([250; 3]));
            image::imageops::replace(&mut pixels, &inner, 0, 7);
            let mut bytes = io::Cursor::new(Vec::new());
            pixels
                .write_to(&mut bytes, image::ImageFormat::Jpeg)
                .unwrap();
            jpeg(
                300,
                200,
                10,
                Some(exif_with_thumbnail(&bytes.into_inner(), 6)),
            )
        };
        let (inner, size) = read("bars.jpg", barred(0)).expect("black bars are cut off");
        assert_eq!((inner.dimensions(), size), ((106, 160), (200, 300)));
        assert!(
            inner.pixels().all(|pixel| pixel[0] > 200),
            "no bar may remain"
        );
        assert!(read("content.jpg", barred(120)).is_none());

        let square = jpeg(150, 150, 250, None);
        let small = jpeg(60, 40, 250, None);
        for (name, thumbnail) in [("square.jpg", &square), ("small.jpg", &small)] {
            let photo = jpeg(300, 200, 10, Some(exif_with_thumbnail(thumbnail, 1)));
            assert!(read(name, photo).is_none(), "{name}");
        }
        assert!(read("plain.jpg", jpeg(300, 200, 10, None)).is_none());
        let broken = jpeg(300, 200, 10, Some(exif_with_thumbnail(&[1, 2, 3, 4], 1)));
        assert!(read("broken.jpg", broken).is_none());

        let not_jpeg = root.join("preview.png");
        std::fs::write(
            &not_jpeg,
            jpeg(300, 200, 10, Some(exif_with_thumbnail(&preview, 1))),
        )
        .unwrap();
        assert!(embedded_preview(&not_jpeg, 144).is_none());
        // Only the test-owned directory is removed.
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn jpeg_and_png_exif_and_absent_metadata_are_read_without_decoding_pixels() {
        use image::ImageEncoder;
        let root = PathBuf::from(format!(".codex/tmp/info-tests-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for extension in ["jpg", "png"] {
            let path = root.join(format!("照片 with spaces.{extension}"));
            let mut output = Vec::new();
            if extension == "jpg" {
                let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut output);
                encoder.set_exif_metadata(fixture_exif()).unwrap();
                encoder
                    .write_image(&[100, 120, 140], 1, 1, image::ExtendedColorType::Rgb8)
                    .unwrap();
            } else {
                let mut encoder = image::codecs::png::PngEncoder::new(&mut output);
                encoder.set_exif_metadata(fixture_exif()).unwrap();
                encoder
                    .write_image(&[100, 120, 140], 1, 1, image::ExtendedColorType::Rgb8)
                    .unwrap();
            }
            std::fs::write(&path, &output).unwrap();
            let details = read_details(&path, Some((1, 1)));
            assert!(details.notice.is_empty(), "{}", details.notice);
            assert!(
                details
                    .rows
                    .iter()
                    .any(|(key, value)| key == "相機型號" && value == "Test Camera")
            );
            assert!(
                details
                    .rows
                    .iter()
                    .any(|(key, value)| key == "ISO" && value == "200")
            );
            assert_eq!(Basic::read(&path).bytes, Some(output.len() as u64));
            std::fs::remove_file(path).unwrap();
        }
        let path = root.join("plain.png");
        image::RgbImage::new(1, 1).save(&path).unwrap();
        let details = read_details(&path, Some((1, 1)));
        assert!(details.notice.contains("未提供 EXIF"));
        assert!(!details.rows.iter().any(|(key, _)| key == "相機型號"));
        std::fs::write(&path, b"bad metadata").unwrap();
        assert!(read_details(&path, None).notice.starts_with("無法讀取"));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn copied_paths_use_normal_drive_and_unc_notation() {
        assert_eq!(
            display_path(Path::new(r"\\?\C:\Photos\a.jpg")),
            r"C:\Photos\a.jpg"
        );
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\server\photos\a.jpg")),
            r"\\server\photos\a.jpg"
        );
    }

    #[test]
    fn sizes_use_decimal_units_and_keep_exact_small_values() {
        assert_eq!(size_label(0), "0 B");
        assert_eq!(size_label(999), "999 B");
        assert_eq!(size_label(1_500), "1.5 kB");
        assert_eq!(size_label(8_400_000), "8.4 MB");
    }
    #[test]
    fn seek_does_not_reset_read_budget() {
        let mut reader = ReadBudget {
            inner: io::Cursor::new(vec![1; 20]),
            remaining: 4,
        };
        let mut bytes = [0; 4];
        reader.read_exact(&mut bytes).unwrap();
        reader.seek(SeekFrom::Start(0)).unwrap();
        assert!(reader.read(&mut bytes).is_err());
    }
    #[test]
    fn missing_files_keep_basic_rows_and_report_the_read_error() {
        let details = read_details(Path::new(".codex/tmp/missing-metadata-fixture.jpg"), None);
        assert!(details.rows.iter().any(|(label, _)| label == "檔名"));
        assert!(!details.rows.iter().any(|(label, _)| label == "檔案大小"));
        assert!(details.notice.starts_with("無法讀取"));
    }
}
