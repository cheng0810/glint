//! Prints one picture on one page, after the desktop's dialog asked for the printer and the paper.
use super::portal::{self, Named, named};
use std::{
    fs::File,
    io::{Seek, Write},
    path::Path,
};
use zbus::zvariant::Fd;

const PORTAL: &str = "org.freedesktop.portal.Print";
/// The name of the dialog and of the job.
const TITLE: &str = "Glint";
const POINTS_PER_MM: f64 = 72. / 25.4;

/// Everything in points, with the page the way it is read.
#[derive(Debug, PartialEq)]
struct Page {
    width: f64,
    height: f64,
    /// Left, bottom, right and top, where a printer may leave nothing.
    margins: [f64; 4],
}

impl Page {
    /// From the answer of the dialog, which gives the paper upright and in millimeters.
    fn chosen(setup: &Named) -> Self {
        let length = |name| {
            let value = setup.get(name).and_then(|value| f64::try_from(value).ok());
            value.filter(|value| value.is_finite() && *value >= 0.)
        };
        let margin = |name| length(name).unwrap_or(6.) * POINTS_PER_MM;
        let paper = length("Width").zip(length("Height"));
        // A4, should a desktop not say.
        let (width, height) = paper
            .filter(|(w, h)| *w > 0. && *h > 0.)
            .unwrap_or((210., 297.));
        let (width, height) = (width * POINTS_PER_MM, height * POINTS_PER_MM);
        let orientation = setup
            .get("Orientation")
            .and_then(|value| <&str>::try_from(value).ok());
        let lies = orientation.is_some_and(|name| name.ends_with("landscape"));
        let (width, height) = if lies {
            (height, width)
        } else {
            (width, height)
        };
        let margins = ["MarginLeft", "MarginBottom", "MarginRight", "MarginTop"].map(margin);
        Self {
            width,
            height,
            margins,
        }
    }

    /// Left, bottom, width and height of the picture, as large as fits and in the middle.
    fn place(&self, picture: (u32, u32)) -> [f64; 4] {
        let [left, bottom, right, top] = self.margins;
        let (mut room, mut corner) = (
            (self.width - left - right, self.height - bottom - top),
            (left, bottom),
        );
        if room.0 <= 0. || room.1 <= 0. {
            (room, corner) = ((self.width, self.height), (0., 0.));
        }
        let (width, height) = (f64::from(picture.0), f64::from(picture.1));
        let scale = (room.0 / width).min(room.1 / height);
        let (width, height) = (width * scale, height * scale);
        [
            corner.0 + (room.0 - width) / 2.,
            corner.1 + (room.1 - height) / 2.,
            width,
            height,
        ]
    }
}

/// A PDF of one page, which takes an RGB JPEG as it is.
fn pdf(jpeg: &[u8], picture: (u32, u32), page: &Page) -> Vec<u8> {
    let [left, bottom, width, height] = page.place(picture);
    let draw = format!("q {width:.3} 0 0 {height:.3} {left:.3} {bottom:.3} cm /P Do Q");
    let objects: [(String, &[u8]); 5] = [
        ("<< /Type /Catalog /Pages 2 0 R >>".into(), b""),
        ("<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(), b""),
        (
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] \
                 /Resources << /XObject << /P 5 0 R >> >> /Contents 4 0 R >>",
                page.width, page.height
            ),
            b"",
        ),
        (format!("<< /Length {} >>", draw.len()), draw.as_bytes()),
        (
            format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
                 /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
                picture.0,
                picture.1,
                jpeg.len()
            ),
            jpeg,
        ),
    ];
    let mut file = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut places = String::new();
    for (index, (head, stream)) in objects.iter().enumerate() {
        places += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{} 0 obj\n{head}\n", index + 1).bytes());
        if !stream.is_empty() {
            file.extend(b"stream\n");
            file.extend(*stream);
            file.extend(b"\nendstream\n");
        }
        file.extend(b"endobj\n");
    }
    let (table, count) = (file.len(), objects.len() + 1);
    file.extend(
        format!(
            "xref\n0 {count}\n0000000000 65535 f \n{places}trailer\n\
             << /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
        )
        .bytes(),
    );
    file
}

/// In memory, as the desktop reads it through the open file alone.
fn hold(bytes: &[u8]) -> std::io::Result<File> {
    let held = rustix::fs::memfd_create("glint-print", rustix::fs::MemfdFlags::CLOEXEC)?;
    let mut file = File::from(held);
    file.write_all(bytes)?;
    file.rewind()?;
    Ok(file)
}

/// Prints an RGB JPEG. Says whether the user went through with it.
pub(crate) fn print(path: &Path) -> Result<bool, String> {
    let jpeg = std::fs::read(path).map_err(|error| error.to_string())?;
    let picture = image::image_dimensions(path).map_err(|error| error.to_string())?;
    // Not after the dialog, which Glint may be closed before.
    crate::hand_over::delete_print_file(path);
    let lies = if picture.0 > picture.1 {
        "landscape"
    } else {
        "portrait"
    };
    let settings = named([("orientation", lies.into())]);
    let setup = named([("Orientation", lies.into())]);
    let chosen = portal::ask(PORTAL, "PreparePrint", Named::new(), |window, options| {
        (window, TITLE, settings, setup, options)
    });
    let mut chosen = match chosen {
        Ok(Some(chosen)) => chosen,
        Ok(None) => return Ok(false),
        // GNOME's answer when the dialog is closed with Escape.
        Err(error) if error == portal::unfinished() => return Ok(false),
        Err(error) => return Err(error),
    };
    let setup = chosen
        .remove("page-setup")
        .and_then(|setup| Named::try_from(setup).ok());
    let page = Page::chosen(&setup.unwrap_or_default());
    let file = hold(&pdf(&jpeg, picture, &page)).map_err(|error| error.to_string())?;
    let token = chosen
        .remove("token")
        .and_then(|token| u32::try_from(token).ok());
    let options = token.map_or_else(Named::new, |token| named([("token", token.into())]));
    let sent = portal::ask(PORTAL, "Print", options, |window, options| {
        (window, TITLE, Fd::from(&file), options)
    })?;
    Ok(sent.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(orientation: &str) -> Named {
        named([
            ("Orientation", orientation.into()),
            ("Width", 100_f64.into()),
            ("Height", 200_f64.into()),
            ("MarginTop", 20_f64.into()),
            ("MarginLeft", 0_f64.into()),
            ("MarginRight", 0_f64.into()),
            ("MarginBottom", 0_f64.into()),
        ])
    }

    fn close(found: [f64; 4], wanted: [f64; 4]) -> bool {
        let pairs = found.into_iter().zip(wanted);
        pairs
            .into_iter()
            .all(|(a, b)| (a / POINTS_PER_MM - b).abs() < 0.01)
    }

    #[test]
    fn the_picture_fills_the_room_between_the_margins() {
        let upright = Page::chosen(&setup("portrait"));
        assert!(close(upright.place((10, 10)), [0., 40., 100., 100.]));
        let lying = Page::chosen(&setup("landscape"));
        assert!(close(lying.place((4000, 1600)), [0., 0., 200., 80.]));
    }

    #[test]
    fn a_silent_or_odd_dialog_still_prints() {
        let page = Page::chosen(&Named::new());
        assert!((page.height / POINTS_PER_MM - 297.).abs() < 0.01);
        let narrow = Page {
            width: 10.,
            height: 10.,
            margins: [6.; 4],
        };
        assert_eq!(narrow.place((1, 1)), [0., 0., 10., 10.]);
    }

    #[test]
    fn every_object_is_where_the_table_says() {
        let page = Page::chosen(&setup("portrait"));
        let file = pdf(b"not really a JPEG", (3, 2), &page);
        let text = String::from_utf8_lossy(&file);
        // The marks of a binary file are the only bytes that are no text.
        let shift = text.len() - file.len();
        let table: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
        assert!(text[table + shift..].starts_with("xref"));
        let places = text[table + shift..].lines().skip(3).take(5);
        for (index, line) in places.enumerate() {
            let at = line[..10].parse::<usize>().unwrap() + shift;
            assert!(text[at..].starts_with(&format!("{} 0 obj", index + 1)));
        }
    }
}
