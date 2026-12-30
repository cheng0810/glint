//! Bundled HEVC decoding, first used when a HEIC/HEIF file is opened. Windows loads it from a
//! library then; the Linux program contains it.
#[cfg(windows)]
use libloading::os::windows::Library;
use moxcms::ColorProfile;
#[cfg(windows)]
use std::sync::OnceLock;
use std::{ffi::CStr, io::Read, path::Path};

#[repr(C)]
#[derive(Default)]
struct NativeImage {
    pixels: *mut u8,
    length: usize,
    width: u32,
    height: u32,
}
type Decode =
    unsafe extern "C" fn(*const u8, usize, *mut NativeImage, *mut std::ffi::c_char, usize) -> i32;
type Free = unsafe extern "C" fn(*mut NativeImage);
struct Api {
    decode: Decode,
    free: Free,
    #[cfg(windows)]
    _library: Library,
}
#[cfg(windows)]
static API: OnceLock<Result<Api, String>> = OnceLock::new();

#[cfg(windows)]
impl Api {
    fn get() -> Result<&'static Self, String> {
        API.get_or_init(Self::load).as_ref().map_err(Clone::clone)
    }

    fn load() -> Result<Self, String> {
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let folder = executable.parent().ok_or(crate::lang::tr(
            "找不到程式目錄",
            "The program folder was not found",
        ))?;
        #[cfg(test)]
        let folder = if folder.file_name().is_some_and(|name| name == "deps") {
            folder.parent().unwrap()
        } else {
            folder
        };
        let path = folder
            .join("codecs")
            .join("heif")
            .join("photoviewer_heif.dll");
        // Dependencies may come only from this DLL's directory or Windows System32.
        // Exclude the application directory, user-added search directories, CWD and PATH.
        let library = unsafe { Library::load_with_flags(&path, 0x00000100 | 0x00000800) };
        let library = library.map_err(|e| {
                crate::say!("HEIC 解碼器無法載入，請保留 codecs/heif 目錄並重新啟動：{} ({e:?})", "The HEIC decoder did not load. Keep the codecs/heif folder and restart: {} ({e:?})",
                    path.display()
                )
            })?;
        unsafe {
            let decode = *library
                .get::<Decode>(b"pv_heif_decode\0")
                .map_err(|e| e.to_string())?;
            let free = *library
                .get::<Free>(b"pv_heif_free\0")
                .map_err(|e| e.to_string())?;
            Ok(Self {
                decode,
                free,
                _library: library,
            })
        }
    }
}

#[cfg(target_os = "linux")]
impl Api {
    fn get() -> Result<&'static Self, String> {
        unsafe extern "C" {
            fn pv_heif_decode(
                data: *const u8,
                length: usize,
                output: *mut NativeImage,
                error: *mut std::ffi::c_char,
                error_capacity: usize,
            ) -> i32;
            fn pv_heif_free(image: *mut NativeImage);
        }
        Ok(&Self {
            decode: pv_heif_decode,
            free: pv_heif_free,
        })
    }
}

#[cfg(all(feature = "self-test", windows))]
pub(crate) fn is_loaded() -> bool {
    API.get().is_some()
}

pub(crate) fn read(path: &Path) -> Result<(image::DynamicImage, Option<ColorProfile>), String> {
    const MAX_INPUT: u64 = 128 * 1024 * 1024;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    file.take(MAX_INPUT + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_INPUT {
        return Err(crate::lang::tr(
            "HEIC 檔案超過 128 MiB 讀取上限",
            "The HEIC file is over the 128 MiB limit",
        )
        .into());
    }
    let api = Api::get()?;
    let mut output = NativeImage::default();
    let mut error = [0 as std::ffi::c_char; 512];
    let code = unsafe {
        (api.decode)(
            data.as_ptr(),
            data.len(),
            &mut output,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    struct Output<'a> {
        image: NativeImage,
        api: &'a Api,
    }
    impl Drop for Output<'_> {
        fn drop(&mut self) {
            unsafe { (self.api.free)(&mut self.image) };
        }
    }
    let output = Output { image: output, api };
    if code != 0 {
        let message = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
        return Err(crate::say!(
            "HEIC 解碼失敗：{message}",
            "HEIC decoding failed: {message}"
        ));
    }
    let decoded = &output.image;
    let expected = (decoded.width as usize)
        .checked_mul(decoded.height as usize)
        .and_then(|v| v.checked_mul(4));
    if decoded.pixels.is_null()
        || decoded.width == 0
        || decoded.height == 0
        || decoded.width > 24000
        || decoded.height > 24000
        || expected != Some(decoded.length)
        || decoded.length > 384 * 1024 * 1024
    {
        return Err(crate::lang::tr(
            "HEIC 解碼器回傳無效影像尺寸",
            "The HEIC decoder returned an invalid image size",
        )
        .into());
    }
    // The bridge owns this buffer until Output drops; copy into Rust-owned RGBA storage.
    let pixels = unsafe { std::slice::from_raw_parts(decoded.pixels, decoded.length) }.to_vec();
    let image = image::RgbaImage::from_raw(decoded.width, decoded.height, pixels).ok_or(
        crate::lang::tr("無效 HEIC 像素資料", "Invalid HEIC pixel data"),
    )?;
    Ok((
        image::DynamicImage::ImageRgba8(image),
        crate::heif_color::profile(&data),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_decoder_handles_concurrent_viewer_and_editor_reads() {
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..8 {
                        let (image, _) = read(Path::new("tests/fixtures/sample.heic")).unwrap();
                        assert_eq!((image.width(), image.height()), (96, 64));
                    }
                });
            }
        });
    }

    #[test]
    fn bundled_decoder_reads_real_heic_and_reports_invalid_content() {
        let (image, _) = read(Path::new("tests/fixtures/sample.heic")).unwrap();
        assert_eq!((image.width(), image.height()), (96, 64));
        let rgba = image.to_rgba8();
        assert!(rgba.get_pixel(90, 4)[0] > 200 && rgba.get_pixel(4, 60)[1] > 200);
        let path = std::path::PathBuf::from(format!(
            ".codex/tmp/invalid-heic-{}.heic",
            std::process::id()
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"invalid heic").unwrap();
        assert!(read(&path).unwrap_err().starts_with("HEIC 解碼失敗"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn real_heic_color_tags_decide_the_shown_colors() {
        let sample = std::fs::read("tests/fixtures/sample.heic").unwrap();
        let tag = sample.windows(6).position(|w| w == b"nclx\0\x01").unwrap();
        let mut wide = sample.clone();
        wide[tag + 5] = 12;
        let path =
            std::path::PathBuf::from(format!(".codex/tmp/wide-heic-{}.heic", std::process::id()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, wide).unwrap();
        let shown = crate::read_image(&path).unwrap().into_rgba8();
        std::fs::remove_file(path).unwrap();
        let (stored, _) = read(Path::new("tests/fixtures/sample.heic")).unwrap();
        let unchanged = crate::read_image(Path::new("tests/fixtures/sample.heic")).unwrap();
        assert_eq!(unchanged, stored, "an sRGB tag must not change pixels");
        assert_ne!(shown, stored.into_rgba8());
    }
}
