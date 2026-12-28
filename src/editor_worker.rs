//! On-demand image loading, preview rendering and full-resolution export.
use crate::{
    Event, Events, Pixels, clipboard,
    editing::{self, Edit},
    exif_copy, read_image,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

pub(super) enum Request {
    Load(PathBuf),
    /// With the shapes that the eraser is on, by their places among the edits.
    Render(u64, Vec<Edit>, Vec<usize>),
    Save(Vec<Edit>, PathBuf),
    Copy(Vec<Edit>, Copying),
}
/// A copy to the clipboard. Its result goes to the viewer, which also hears of it once the editor
/// was left.
pub(super) struct Copying {
    pub id: u64,
    /// The newest copy of all, which replaces the others.
    pub latest: Arc<AtomicU64>,
    pub generation: u64,
    pub tx: Events,
}
pub(super) enum Response {
    Loaded(Result<(Pixels, (u32, u32)), String>),
    Rendered(u64, Result<Preview, String>),
    /// The saved path, and whether all the EXIF that could be carried over was.
    Saved(Result<Option<(PathBuf, bool)>, String>),
}
pub(super) struct Preview {
    pub image: Pixels,
    pub dimensions: (u32, u32),
    pub comparison: Arc<image::RgbaImage>,
}
pub(super) struct Worker {
    pub(super) tx: mpsc::Sender<Request>,
    pub(super) rx: mpsc::Receiver<Response>,
}
fn pixels(image: image::RgbaImage) -> Pixels {
    Pixels::new(image::DynamicImage::ImageRgba8(image))
}
pub(super) fn worker() -> Worker {
    let (tx, requests) = mpsc::channel();
    let (responses, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut full = None;
        // Read with the pixels, so a copy cannot pair them with a file replaced since.
        let mut exif = Ok(None);
        let mut preview = None;
        let mut comparison: Option<(Vec<Edit>, Arc<image::RgbaImage>)> = None;
        let mut deferred = None;
        let mut left = false;
        loop {
            let Some(mut request) = deferred.take().or_else(|| requests.recv().ok()) else {
                break;
            };
            // Nobody waits for the rest, but a copy still goes to the clipboard.
            if left && !matches!(request, Request::Copy(..)) {
                continue;
            }
            // Coalesce previews, but preserve load/save ordering and the final displayed preview.
            if matches!(request, Request::Render(..)) {
                while let Ok(newer) = requests.try_recv() {
                    if matches!(newer, Request::Render(..)) {
                        request = newer;
                    } else {
                        deferred = Some(newer);
                        break;
                    }
                }
            }
            let response = match request {
                Request::Load(path) => {
                    comparison = None;
                    let result = read_image(&path).map(|image| {
                        let dims = (image.width(), image.height());
                        // Smaller photos keep their size, so edits look as they will be saved.
                        let small = if dims.0.max(dims.1) > editing::PREVIEW {
                            image
                                .thumbnail(editing::PREVIEW, editing::PREVIEW)
                                .into_rgba8()
                        } else {
                            image.to_rgba8()
                        };
                        let first = pixels(small.clone());
                        full = Some(image.into_rgba8());
                        exif = exif_copy::read(&path);
                        preview = Some(small);
                        (first, dims)
                    });
                    Response::Loaded(result)
                }
                Request::Render(id, ops, faded) => {
                    let result = preview
                        .as_ref()
                        .ok_or_else(|| {
                            crate::lang::tr("編輯影像尚未載入", "The image has not loaded yet")
                                .to_string()
                        })
                        .and_then(|source| {
                            let rendered = editing::render_fading(source, &ops, &faded)?;
                            let original = full.as_ref().unwrap();
                            let geometry: Vec<_> = ops
                                .iter()
                                .filter(|operation| operation.is_geometry())
                                .cloned()
                                .collect();
                            if comparison
                                .as_ref()
                                .is_none_or(|(previous, _)| *previous != geometry)
                            {
                                comparison = Some((
                                    geometry.clone(),
                                    Arc::new(editing::render(source, &geometry)?),
                                ));
                            }
                            Ok(Preview {
                                image: pixels(rendered),
                                dimensions: editing::dimensions(
                                    original.width(),
                                    original.height(),
                                    &ops,
                                ),
                                comparison: comparison.as_ref().unwrap().1.clone(),
                            })
                        });
                    Response::Rendered(id, result)
                }
                Request::Copy(ops, copying) => {
                    let wanted = || copying.latest.load(Ordering::Relaxed) == copying.id;
                    if wanted() {
                        let result = full
                            .as_ref()
                            .ok_or_else(|| {
                                crate::lang::tr("編輯影像尚未載入", "The image has not loaded yet")
                                    .to_string()
                            })
                            .and_then(|source| editing::render(source, &ops))
                            .and_then(|image| clipboard::copy(image, wanted));
                        let copied = Event::Copied(copying.id, copying.generation, result);
                        let _ = copying.tx.send(copied);
                    }
                    continue;
                }
                Request::Save(ops, source_path) => {
                    let stem = source_path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let dialog = rfd::FileDialog::new()
                        .set_title(crate::lang::tr("另存編輯副本", "Save an edited copy"))
                        .set_directory(source_path.parent().unwrap_or(Path::new(".")))
                        .set_file_name(format!("{stem}-edited.png"))
                        .add_filter(
                            crate::lang::tr("PNG（保留透明度）", "PNG (keeps transparency)"),
                            &["png"],
                        )
                        .add_filter("JPEG", &["jpg", "jpeg"]);
                    #[cfg(feature = "self-test")]
                    let selected = if std::env::var_os("GLINT_SELF_TEST").is_some() {
                        Some(PathBuf::from(format!(
                            "test-output/editor-integration-{}.png",
                            std::process::id()
                        )))
                    } else {
                        dialog.save_file()
                    };
                    #[cfg(not(feature = "self-test"))]
                    let selected = dialog.save_file();
                    Response::Saved(match selected {
                        None => Ok(None),
                        Some(mut path) => {
                            if path.extension().is_none() {
                                path.set_extension("png");
                            }
                            full.as_ref()
                                .ok_or_else(|| {
                                    crate::lang::tr("沒有可儲存的影像", "There is no image to save")
                                        .to_string()
                                })
                                .and_then(|source| editing::render(source, &ops))
                                .and_then(|image| {
                                    let block = exif.as_ref().ok().and_then(Option::as_deref);
                                    editing::save_copy(image, &path, block)
                                })
                                .map(|fits| Some((path, fits && exif.is_ok())))
                        }
                    })
                }
            };
            left = responses.send(response).is_err();
        }
    });
    Worker { tx, rx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_copy_outlives_the_editor() {
        let (sender, events) = mpsc::sync_channel(1);
        let Worker { tx, rx } = worker();
        drop(rx);
        // Without a photo the copy fails, which leaves the clipboard alone.
        let copying = Copying {
            id: 1,
            latest: Arc::new(AtomicU64::new(1)),
            generation: 7,
            tx: Events(sender),
        };
        for request in [
            Request::Render(1, Vec::new(), Vec::new()),
            Request::Copy(Vec::new(), copying),
        ] {
            tx.send(request).unwrap();
        }
        drop(tx);
        let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(event, Event::Copied(1, 7, Err(_))));
    }
}
