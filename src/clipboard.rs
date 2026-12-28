//! Puts a photo on the Windows clipboard, as a bitmap every program reads and, when the photo has
//! transparency, as a PNG for the programs that keep it.
use image::RgbaImage;
use std::{ffi::c_void, io::Cursor, ptr, thread, time::Duration};

const CF_DIB: u32 = 8;
const GMEM_MOVEABLE: u32 = 2;
const HEADER_SIZE: usize = 40;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(window: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: *mut c_void) -> *mut c_void;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
}

/// A bottom-up 32-bit bitmap. Transparency is flattened onto white, because programs disagree on
/// what the fourth byte means.
pub(crate) fn bitmap(image: &RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let size = width as usize * height as usize * 4;
    let mut bytes = Vec::with_capacity(HEADER_SIZE + size);
    bytes.extend_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    bytes.extend_from_slice(&(width as i32).to_le_bytes());
    bytes.extend_from_slice(&(height as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&(size as u32).to_le_bytes());
    bytes.resize(HEADER_SIZE, 0);
    let row = width as usize * 4;
    for line in image.as_raw().chunks_exact(row.max(1)).rev() {
        for pixel in line.chunks_exact(4) {
            let alpha = u32::from(pixel[3]);
            let flat = |value: u8| ((u32::from(value) * alpha + 255 * (255 - alpha)) / 255) as u8;
            bytes.extend_from_slice(&[flat(pixel[2]), flat(pixel[1]), flat(pixel[0]), 255]);
        }
    }
    bytes
}

fn png(image: &RgbaImage) -> Result<Option<Vec<u8>>, String> {
    if image.pixels().all(|pixel| pixel[3] == 255) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

/// Memory for the clipboard, filled before opening it so that it stays open only briefly.
struct Block(*mut c_void);

impl Block {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        // SAFETY: the block is `bytes.len()` long, and `Drop` frees it on failure.
        unsafe {
            let block = Self(GlobalAlloc(GMEM_MOVEABLE, bytes.len()));
            if block.0.is_null() {
                return Err(crate::lang::tr("記憶體不足", "Not enough memory").into());
            }
            let target = GlobalLock(block.0);
            if target.is_null() {
                return Err(crate::lang::tr("記憶體不足", "Not enough memory").into());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len());
            GlobalUnlock(block.0);
            Ok(block)
        }
    }

    /// The clipboard owns the memory once this succeeds.
    fn place(mut self, format: u32) -> bool {
        // SAFETY: the clipboard is open on this thread and the block is unlocked.
        let placed = !unsafe { SetClipboardData(format, self.0) }.is_null();
        if placed {
            self.0 = ptr::null_mut();
        }
        placed
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: nothing else owns the block.
            unsafe { GlobalFree(self.0) };
        }
    }
}

/// What the last copy of a test held, which leaves the real clipboard alone.
#[cfg(feature = "self-test")]
pub(crate) static COPIED: std::sync::Mutex<Option<RgbaImage>> = std::sync::Mutex::new(None);

/// `wanted` is asked with the clipboard open, so that an older copy cannot land after a newer one.
pub(crate) fn copy(image: RgbaImage, wanted: impl Fn() -> bool) -> Result<(), String> {
    let bitmap_bytes = bitmap(&image);
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        *COPIED.lock().unwrap() = Some(image);
        return Ok(());
    }
    // The bitmap is enough to paste, so the PNG is optional from here on.
    let png_bytes = png(&image).ok().flatten();
    drop(image);
    let bitmap = Block::new(&bitmap_bytes)?;
    drop(bitmap_bytes);
    let png = png_bytes
        .as_deref()
        .and_then(|bytes| Block::new(bytes).ok());
    drop(png_bytes);
    // Another program may be reading the clipboard for a moment.
    let opened = (0..10).any(|_| {
        // SAFETY: no window owns this session, and it is closed below.
        let opened = unsafe { OpenClipboard(0) } != 0;
        if !opened {
            thread::sleep(Duration::from_millis(20));
        }
        opened
    });
    if !opened {
        return Err(crate::lang::tr(
            "剪貼簿正在被其他程式使用",
            "Another program is using the clipboard",
        )
        .into());
    }
    // SAFETY: the clipboard is open on this thread.
    let result = (|| {
        if !wanted() {
            return Ok(());
        }
        if unsafe { EmptyClipboard() } == 0 {
            return Err(
                crate::lang::tr("無法清空剪貼簿", "Unable to clear the clipboard").to_string(),
            );
        }
        if !bitmap.place(CF_DIB) {
            return Err(
                crate::lang::tr("無法寫入剪貼簿", "Unable to write to the clipboard").to_string(),
            );
        }
        if let Some(png) = png {
            let name: Vec<u16> = "PNG".encode_utf16().chain([0]).collect();
            // SAFETY: `name` ends with a null.
            let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
            if format != 0 {
                png.place(format);
            }
        }
        Ok(())
    })();
    // SAFETY: opened above.
    unsafe { CloseClipboard() };
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn bitmaps_run_bottom_up_in_blue_green_red_order_over_white() {
        let mut image = RgbaImage::new(2, 2);
        image.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
        image.put_pixel(1, 0, Rgba([0, 0, 0, 0]));
        image.put_pixel(0, 1, Rgba([40, 50, 60, 255]));
        image.put_pixel(1, 1, Rgba([0, 0, 0, 128]));
        let bytes = bitmap(&image);
        assert_eq!(bytes.len(), HEADER_SIZE + 16);
        assert_eq!(&bytes[..4], &40u32.to_le_bytes());
        assert_eq!(&bytes[4..12], &[2, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&bytes[14..16], &32u16.to_le_bytes());
        let pixels = &bytes[HEADER_SIZE..];
        assert_eq!(&pixels[..4], &[60, 50, 40, 255]);
        assert_eq!(&pixels[4..8], &[127, 127, 127, 255]);
        assert_eq!(&pixels[8..12], &[30, 20, 10, 255]);
        assert_eq!(&pixels[12..], &[255, 255, 255, 255]);
    }

    #[test]
    fn only_photos_with_transparency_also_get_a_png() {
        let solid = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255]));
        assert!(png(&solid).unwrap().is_none());
        let clear = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 0]));
        assert!(png(&clear).unwrap().unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    #[ignore = "replaces the contents of the real clipboard"]
    fn a_real_copy_reaches_the_clipboard() {
        copy(
            RgbaImage::from_pixel(3, 2, Rgba([200, 100, 50, 128])),
            || true,
        )
        .unwrap();
    }
}
