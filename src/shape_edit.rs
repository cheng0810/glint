//! Picking up shapes that are already drawn. Distances are pixels of the picture a shape was
//! drawn on, which later turns and crops move but never scale.
use crate::annotate::{self, Shape};
use crate::editor_geometry::Point;

/// Letters smaller than this share of the longer side are no longer text.
const SMALLEST_TEXT: f32 = 0.01;
const LARGEST_TEXT: f32 = 0.3;

fn place(point: Point, size: Point) -> Point {
    (point.0 * size.0, point.1 * size.1)
}

/// Far wider than the picture, text could not be drawn at full resolution.
pub fn largest_text(text: &str) -> f32 {
    let (width, height) = annotate::text_extent(text);
    LARGEST_TEXT.min(2. / width.max(height).max(0.1))
}

fn brushed(points: &[Point], width: f32, size: Point) -> (Vec<Point>, f32) {
    let path = points.iter().map(|point| place(*point, size)).collect();
    (path, width * size.0.max(size.1) / 2.)
}

fn apart(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The points a shape is resized by: the ends of an arrow, or upper left, upper right, lower
/// left and lower right.
pub fn grips(shape: &Shape, size: Point) -> Vec<Point> {
    let (upper, lower) = match shape {
        Shape::Arrow { from, to, .. } => return vec![place(*from, size), place(*to, size)],
        Shape::Mosaic { from, to, .. } => (
            place((from.0.min(to.0), from.1.min(to.1)), size),
            place((from.0.max(to.0), from.1.max(to.1)), size),
        ),
        Shape::Smear { points, width, .. } => {
            let (path, radius) = brushed(points, *width, size);
            annotate::around(&path, radius)
        }
        Shape::Stroke { points, width, .. } => {
            let (path, radius) = brushed(points, *width, size);
            annotate::around(&path, radius)
        }
        Shape::Frame { from, to, .. } => {
            let corners = [place(*from, size), place(*to, size)];
            annotate::around(&corners, 0.)
        }
        Shape::Number {
            at, size: across, ..
        } => annotate::around(&[place(*at, size)], across * size.0.max(size.1) / 2.),
        Shape::Text {
            at,
            size: height,
            text,
            backing,
            ..
        } => {
            let (mut width, mut down) = annotate::text_extent(text);
            if *backing == annotate::Backing::Fill {
                width += annotate::PADDING.0 * 2.;
                down += annotate::PADDING.1 * 2.;
            }
            let height = height * size.0.max(size.1);
            let (x, y) = place(*at, size);
            let (w, h) = (width * height / 2., down * height / 2.);
            ((x - w, y - h), (x + w, y + h))
        }
    };
    vec![upper, (lower.0, upper.1), (upper.0, lower.1), lower]
}

/// The line around a shape.
pub fn outline(shape: &Shape, size: Point) -> Vec<Point> {
    match shape {
        Shape::Arrow {
            from,
            to,
            size: thickness,
            ..
        } => annotate::arrow(
            place(*from, size),
            place(*to, size),
            thickness * size.0.max(size.1),
        ),
        _ => {
            let grips = grips(shape, size);
            vec![grips[0], grips[1], grips[3], grips[2]]
        }
    }
}

pub fn touches(shape: &Shape, size: Point, point: Point, tolerance: f32) -> bool {
    match shape {
        // Hidden while it is being changed.
        Shape::Text { text, .. } if text.is_empty() => return false,
        Shape::Smear { points, width, .. } | Shape::Stroke { points, width, .. } => {
            let (path, radius) = brushed(points, *width, size);
            return annotate::off_path(&path, point) <= radius + tolerance;
        }
        // The middle of a frame is free for what it points out.
        Shape::Frame {
            from,
            to,
            width,
            round,
            ..
        } => {
            let path = annotate::frame(place(*from, size), place(*to, size), *round);
            let radius = width * size.0.max(size.1) / 2.;
            return annotate::off_path(&path, point) <= radius + tolerance;
        }
        Shape::Number {
            at, size: across, ..
        } => {
            let radius = across * size.0.max(size.1) / 2.;
            return apart(place(*at, size), point) <= radius + tolerance;
        }
        _ => {}
    }
    let outline = outline(shape, size);
    !outline.is_empty() && annotate::distance(&outline, point) <= tolerance
}

/// The grip under a point. Inside a small shape they shrink, to leave a part to move it by.
pub fn grip(shape: &Shape, size: Point, point: Point, tolerance: f32) -> Option<usize> {
    let grips = grips(shape, size);
    let mut reach = tolerance;
    if touches(shape, size, point, 0.) {
        let sides = grips.iter().skip(1).map(|corner| apart(grips[0], *corner));
        reach = reach.min(sides.fold(f32::MAX, f32::min) / 4.);
    }
    let near = |index: &usize| apart(grips[*index], point);
    (0..grips.len())
        .filter(|index| near(index) <= reach)
        .min_by(|a, b| near(a).total_cmp(&near(b)))
}

/// The shape after dragging it, or one of its grips, between two points. `None` if that would
/// leave less than `shortest` of it.
pub fn dragged(
    shape: &Shape,
    size: Point,
    grip: Option<usize>,
    (start, end): (Point, Point),
    shortest: f32,
) -> Option<Shape> {
    let by = ((end.0 - start.0) / size.0, (end.1 - start.1) / size.1);
    let shift = |point: &mut Point| *point = (point.0 + by.0, point.1 + by.1);
    let mut changed = shape.clone();
    match (&mut changed, grip) {
        (Shape::Text { at, .. } | Shape::Number { at, .. }, None) => shift(at),
        (
            Shape::Arrow { from, to, .. }
            | Shape::Mosaic { from, to, .. }
            | Shape::Frame { from, to, .. },
            None,
        ) => {
            shift(from);
            shift(to);
        }
        (Shape::Smear { points, .. } | Shape::Stroke { points, .. }, None) => {
            points.iter_mut().for_each(shift);
        }
        (Shape::Smear { points, width, .. } | Shape::Stroke { points, width, .. }, Some(grip)) => {
            // The path stretches with its box, and the brush stays as wide.
            let (path, radius) = brushed(points, *width, size);
            let (upper, lower) = annotate::around(&path, radius);
            let by = (end.0 - start.0, end.1 - start.1);
            let stretch = |from: f32, to: f32, by: f32, first: bool| {
                let (new_from, new_to) = if first {
                    (from + by, to)
                } else {
                    (from, to + by)
                };
                let (old, new) = (to - from - radius * 2., new_to - new_from - radius * 2.);
                (new >= 0.).then_some((new_from + radius, if old > 0.5 { new / old } else { 1. }))
            };
            let (left, across) = stretch(upper.0, lower.0, by.0, grip % 2 == 0)?;
            let (top, down) = stretch(upper.1, lower.1, by.1, grip < 2)?;
            for (point, old) in points.iter_mut().zip(&path) {
                *point = (
                    (left + (old.0 - upper.0 - radius) * across) / size.0,
                    (top + (old.1 - upper.1 - radius) * down) / size.1,
                );
            }
        }
        (Shape::Arrow { from, to, .. }, Some(grip)) => {
            shift(if grip == 0 { from } else { to });
            if apart(place(*from, size), place(*to, size)) < shortest {
                return None;
            }
        }
        (Shape::Mosaic { from, to, .. } | Shape::Frame { from, to, .. }, Some(grip)) => {
            let left = if from.0 <= to.0 {
                (&mut from.0, &mut to.0)
            } else {
                (&mut to.0, &mut from.0)
            };
            let upper = if from.1 <= to.1 {
                (&mut from.1, &mut to.1)
            } else {
                (&mut to.1, &mut from.1)
            };
            *(if grip % 2 == 0 { left.0 } else { left.1 }) += by.0;
            *(if grip < 2 { upper.0 } else { upper.1 }) += by.1;
            if (from.0 - to.0).abs() * size.0 < shortest
                || (from.1 - to.1).abs() * size.1 < shortest
            {
                return None;
            }
        }
        (
            Shape::Number {
                at, size: across, ..
            },
            Some(_),
        ) => {
            let middle = place(*at, size);
            let grown = *across * apart(end, middle) / apart(start, middle).max(0.001);
            *across = grown.clamp(SMALLEST_TEXT.min(*across), LARGEST_TEXT);
        }
        (
            Shape::Text {
                at,
                size: height,
                text,
                ..
            },
            Some(_),
        ) => {
            let middle = place(*at, size);
            let largest = largest_text(text).max(*height);
            let grown = *height * apart(end, middle) / apart(start, middle).max(0.001);
            *height = grown.clamp(SMALLEST_TEXT.min(*height), largest);
        }
    }
    Some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Point = (1000., 500.);
    const COLOR: [u8; 4] = [1, 2, 3, 255];
    const COVER: annotate::Cover = annotate::Cover {
        style: annotate::Style::Tiles,
        grain: 0.03,
        color: [1, 2, 3],
    };

    #[test]
    fn a_brushed_path_is_picked_along_its_line_and_stretched_by_its_box() {
        let smear = Shape::Smear {
            points: vec![(0.2, 0.2), (0.6, 0.2), (0.6, 0.6)],
            width: 0.04,
            cover: COVER,
        };
        assert!(touches(&smear, SIZE, (400., 118.), 0.));
        assert!(!touches(&smear, SIZE, (400., 200.), 8.));
        let rounded = |shape: &Shape| {
            let grips = grips(shape, SIZE).into_iter();
            grips
                .map(|p| (p.0.round(), p.1.round()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rounded(&smear),
            [(180., 80.), (620., 80.), (180., 320.), (620., 320.)]
        );
        assert_eq!(grip(&smear, SIZE, (620., 320.), 8.), Some(3));
        let larger = dragged(&smear, SIZE, Some(3), ((620., 320.), (720., 420.)), 8.).unwrap();
        assert_eq!(rounded(&larger)[3], (720., 420.));
        assert_eq!(rounded(&larger)[0], (180., 80.));
        let moved = dragged(&smear, SIZE, None, ((0., 0.), (10., 20.)), 8.).unwrap();
        assert_eq!(rounded(&moved)[0], (190., 100.));
        let crossed = dragged(&smear, SIZE, Some(3), ((620., 320.), (100., 320.)), 8.);
        assert_eq!(crossed, None);
        // A level line has no height to stretch.
        let line = Shape::Smear {
            points: vec![(0.2, 0.2), (0.6, 0.2)],
            width: 0.04,
            cover: COVER,
        };
        let longer = dragged(&line, SIZE, Some(3), ((620., 120.), (720., 160.)), 8.).unwrap();
        assert_eq!(rounded(&longer)[..2], [(180., 80.), (720., 80.)]);
    }

    fn arrow() -> Shape {
        Shape::Arrow {
            from: (0.2, 0.2),
            to: (0.6, 0.2),
            size: 0.01,
            color: COLOR,
        }
    }

    #[test]
    fn an_arrow_is_picked_along_its_shaft_and_by_its_ends() {
        let arrow = arrow();
        assert!(touches(&arrow, SIZE, (400., 104.), 8.));
        assert!(!touches(&arrow, SIZE, (400., 140.), 8.));
        assert_eq!(grip(&arrow, SIZE, (603., 103.), 8.), Some(1));
        assert_eq!(grip(&arrow, SIZE, (400., 100.), 8.), None);
        let moved = dragged(&arrow, SIZE, None, ((400., 100.), (500., 150.)), 8.).unwrap();
        assert_eq!(
            grips(&moved, SIZE)
                .iter()
                .map(|p| (p.0.round(), p.1.round()))
                .collect::<Vec<_>>(),
            [(300., 150.), (700., 150.)]
        );
        let still = dragged(&arrow, SIZE, None, ((400., 100.), (400., 100.)), 8.);
        assert_eq!(still, Some(arrow.clone()));
        let onto_itself = ((600., 100.), (201., 100.));
        assert_eq!(dragged(&arrow, SIZE, Some(1), onto_itself, 8.), None);
    }

    #[test]
    fn a_mosaic_corner_moves_alone_however_it_was_drawn() {
        for (from, to) in [((0.2, 0.2), (0.6, 0.6)), ((0.6, 0.2), (0.2, 0.6))] {
            let shape = Shape::Mosaic {
                from,
                to,
                cover: COVER,
            };
            assert_eq!(grip(&shape, SIZE, (201., 299.), 8.), Some(2));
            let changed = dragged(&shape, SIZE, Some(2), ((200., 300.), (100., 400.)), 8.).unwrap();
            let rounded: Vec<_> = grips(&changed, SIZE)
                .iter()
                .map(|p| (p.0.round(), p.1.round()))
                .collect();
            assert_eq!(
                rounded,
                [(100., 100.), (600., 100.), (100., 400.), (600., 400.)]
            );
        }
        // A strip is moved by its middle although every grip is within reach of it.
        let strip = Shape::Mosaic {
            from: (0.2, 0.2),
            to: (0.22, 0.22),
            cover: COVER,
        };
        assert_eq!(grip(&strip, SIZE, (210., 105.), 20.), None);
        assert_eq!(grip(&strip, SIZE, (190., 95.), 20.), Some(0));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "text is not drawn on Linux yet")]
    fn text_grows_about_its_middle_and_stays_drawable() {
        let text = Shape::Text {
            at: (0.5, 0.5),
            size: 0.05,
            color: COLOR,
            text: "微光 Glint".into(),
            backing: annotate::Backing::None,
        };
        let corner = grips(&text, SIZE)[3];
        assert!(corner.0 > 560. && corner.1 > 260.);
        assert!(touches(&text, SIZE, (500., 250.), 0.));
        let twice = (corner.0 * 2. - 500., corner.1 * 2. - 250.);
        let size = |shape: Option<Shape>| match shape {
            Some(Shape::Text { size, at, .. }) => {
                assert_eq!(at, (0.5, 0.5));
                size
            }
            _ => panic!("no text"),
        };
        let doubled = size(dragged(&text, SIZE, Some(3), (corner, twice), 8.));
        assert!((doubled - 0.1).abs() < 0.001);
        let far = size(dragged(&text, SIZE, Some(3), (corner, (90000., 9000.)), 8.));
        assert!(far <= LARGEST_TEXT);
        let gone = size(dragged(&text, SIZE, Some(3), (corner, (500., 250.)), 8.));
        assert_eq!(gone, SMALLEST_TEXT);
    }

    #[test]
    fn hidden_text_is_not_touched() {
        let shape = Shape::Text {
            at: (0.5, 0.5),
            size: 0.1,
            color: COLOR,
            text: String::new(),
            backing: annotate::Backing::None,
        };
        assert!(!touches(&shape, (400., 300.), (200., 150.), 8.));
        assert!(!grips(&shape, (400., 300.)).is_empty());
    }
}
