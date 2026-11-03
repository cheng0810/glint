//! File facts and on-demand EXIF reading. No worker or EXIF parsing runs at launch.
use crate::Event;
use chrono::{DateTime, Local};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, mpsc},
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
        let format = match path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => "JPEG",
            "png" => "PNG",
            _ => "未知格式",
        }
        .to_string();
        Self {
            format,
            bytes: metadata.as_ref().map(|m| m.len()),
            modified: metadata.and_then(|m| m.modified().ok()),
        }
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
            return Err(io::Error::other("EXIF 讀取超過 64 MiB 額度"));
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

pub(crate) fn read_details(path: &Path, dimensions: Option<(u32, u32)>) -> Details {
    let basic = Basic::read(path);
    let mut rows = vec![
        (
            "檔名".into(),
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ),
        ("格式".into(), basic.format),
    ];
    if let Some((width, height)) = dimensions {
        rows.push(("影像尺寸".into(), format!("{width} × {height} 像素")));
    }
    if let Some(bytes) = basic.bytes {
        rows.push((
            "檔案大小".into(),
            format!("{}（{bytes} 位元組）", size_label(bytes)),
        ));
    }
    if let Some(modified) = basic.modified {
        let local: DateTime<Local> = modified.into();
        rows.push((
            "修改時間".into(),
            local.format("%Y-%m-%d %H:%M:%S %:z").to_string(),
        ));
    }
    #[cfg(feature = "self-test")]
    EXIF_READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let exif = File::open(path).map_err(exif::Error::Io).and_then(|file| {
        let reader = ReadBudget {
            inner: file,
            remaining: 64 * 1024 * 1024,
        };
        exif::Reader::new().read_from_container(&mut BufReader::new(reader))
    });
    let notice = match exif {
        Ok(exif) => {
            let before = rows.len();
            for (tag, label) in [
                (exif::Tag::DateTimeOriginal, "拍攝時間"),
                (exif::Tag::OffsetTimeOriginal, "拍攝時區"),
                (exif::Tag::Make, "相機廠牌"),
                (exif::Tag::Model, "相機型號"),
                (exif::Tag::LensModel, "鏡頭"),
                (exif::Tag::PhotographicSensitivity, "ISO"),
                (exif::Tag::FNumber, "光圈"),
                (exif::Tag::ExposureTime, "快門"),
                (exif::Tag::FocalLength, "焦距"),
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
                "EXIF 未提供拍攝資訊".into()
            } else {
                String::new()
            }
        }
        Err(exif::Error::NotFound(_)) => "檔案未提供 EXIF 拍攝資訊".into(),
        Err(error) => format!("無法讀取拍攝資訊：{error}"),
    };
    Details { rows, notice }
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
    pub fn new(tx: mpsc::SyncSender<Event>) -> Self {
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
