//! Picking up shapes that are already drawn. Distances are pixels of the picture a shape was
//! drawn on, which later turns and crops move but never scale.
use crate::annotate::{self, Shape};
use crate::editor_geometry::Point;

/// Letters smaller than this share of the longer side are no longer text.
const SMALLEST_TEXT: f32 = 0.01;
const LARGEST_TEXT: f32 = 0.5;

fn place(point: Point, size: Point) -> Point {
    (point.0 * size.0, point.1 * size.1)
}

fn apart(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The points a shape is resized by: the ends of an arrow, or upper left, upper right, lower
/// left and lower right.
pub fn grips(shape: &Shape, size: Point) -> Vec<Point> {
    let (upper, lower) = match shape {
        Shape::Arrow { from, to, .. } => return vec![place(*from, size), place(*to, size)],
        Shape::Mosaic { from, to } => (
            place((from.0.min(to.0), from.1.min(to.1)), size),
            place((from.0.max(to.0), from.1.max(to.1)), size),
        ),
        Shape::Text {
            at,
            size: height,
            text,
            ..
        } => {
            let extent = annotate::text_extent(text);
            let height = height * size.0.max(size.1);
            let (x, y) = place(*at, size);
            let (w, h) = (extent.0 * height / 2., extent.1 * height / 2.);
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
        (Shape::Text { at, .. }, None) => shift(at),
        (Shape::Arrow { from, to, .. } | Shape::Mosaic { from, to }, None) => {
            shift(from);
            shift(to);
        }
        (Shape::Arrow { from, to, .. }, Some(grip)) => {
            shift(if grip == 0 { from } else { to });
            if apart(place(*from, size), place(*to, size)) < shortest {
                return None;
            }
        }
        (Shape::Mosaic { from, to }, Some(grip)) => {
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
            Shape::Text {
                at,
                size: height,
                text,
                ..
            },
            Some(_),
        ) => {
            let middle = place(*at, size);
            // Far wider than the picture, it could not be drawn at full resolution.
            let widest = 2. / annotate::text_extent(text).0.max(0.1);
            let largest = LARGEST_TEXT.min(widest).max(*height);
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
    const COLOR: [u8; 3] = [1, 2, 3];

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
            let shape = Shape::Mosaic { from, to };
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
        };
        assert_eq!(grip(&strip, SIZE, (210., 105.), 20.), None);
        assert_eq!(grip(&strip, SIZE, (190., 95.), 20.), Some(0));
    }

    #[test]
    fn text_grows_about_its_middle_and_stays_drawable() {
        let text = Shape::Text {
            at: (0.5, 0.5),
            size: 0.05,
            color: COLOR,
            text: "微光 Glint".into(),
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
}
