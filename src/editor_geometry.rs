//! Coordinates stay attached to each operation, so older annotations remain editable
//! after later crops, rotations and flips. No image buffers are stored here.
use crate::editing::{self, Edit};

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: (a.0 - b.0).abs(),
            h: (a.1 - b.1).abs(),
        }
    }

    pub fn corners(self) -> [Point; 4] {
        [
            (self.x, self.y),
            (self.x + self.w, self.y),
            (self.x, self.y + self.h),
            (self.x + self.w, self.y + self.h),
        ]
    }

    pub fn contains(self, point: Point, tolerance: Point) -> bool {
        point.0 >= self.x - tolerance.0
            && point.0 <= self.x + self.w + tolerance.0
            && point.1 >= self.y - tolerance.1
            && point.1 <= self.y + self.h + tolerance.1
    }

    pub fn corner(self, point: Point, tolerance: Point) -> Option<usize> {
        self.corners().iter().position(|corner| {
            (point.0 - corner.0).abs() <= tolerance.0 && (point.1 - corner.1).abs() <= tolerance.1
        })
    }

    pub fn moved(self, delta: Point) -> Self {
        Self {
            x: (self.x + delta.0).clamp(0., (1. - self.w).max(0.)),
            y: (self.y + delta.1).clamp(0., (1. - self.h).max(0.)),
            ..self
        }
    }
}

pub fn crop_rect(anchor: Point, point: Point, ratio: Option<f32>) -> Rect {
    let mut width = (point.0 - anchor.0).abs();
    let mut height = (point.1 - anchor.1).abs();
    let right = point.0 >= anchor.0;
    let down = point.1 >= anchor.1;
    let max_width = if right { 1. - anchor.0 } else { anchor.0 };
    let max_height = if down { 1. - anchor.1 } else { anchor.1 };
    if let Some(ratio) = ratio {
        width = width
            .max(height * ratio)
            .min(max_width)
            .min(max_height * ratio);
        height = width / ratio;
    } else {
        width = width.min(max_width);
        height = height.min(max_height);
    }
    Rect {
        x: if right { anchor.0 } else { anchor.0 - width },
        y: if down { anchor.1 } else { anchor.1 - height },
        w: width,
        h: height,
    }
}

#[derive(Clone, Copy)]
pub struct Transform {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    x: f32,
    y: f32,
}

impl Transform {
    fn identity() -> Self {
        Self {
            a: 1.,
            b: 0.,
            c: 0.,
            d: 1.,
            x: 0.,
            y: 0.,
        }
    }

    pub fn map(self, point: Point) -> Point {
        (
            self.a * point.0 + self.b * point.1 + self.x,
            self.c * point.0 + self.d * point.1 + self.y,
        )
    }

    pub fn inverse(self, point: Point) -> Point {
        let determinant = self.a * self.d - self.b * self.c;
        let point = (point.0 - self.x, point.1 - self.y);
        (
            (self.d * point.0 - self.b * point.1) / determinant,
            (-self.c * point.0 + self.a * point.1) / determinant,
        )
    }

    fn then(self, next: Self) -> Self {
        let origin = next.map((self.x, self.y));
        Self {
            a: next.a * self.a + next.b * self.c,
            b: next.a * self.b + next.b * self.d,
            c: next.c * self.a + next.d * self.c,
            d: next.c * self.b + next.d * self.d,
            x: origin.0,
            y: origin.1,
        }
    }
}

pub fn annotation_kind(edit: &Edit) -> i32 {
    match edit {
        Edit::Text { .. } => 1,
        Edit::Arrow { .. } => 2,
        Edit::Shape { .. } => 3,
        Edit::Stroke { .. } => 4,
        _ => 0,
    }
}

pub fn object_transform(ops: &[Edit], index: usize, original: (u32, u32)) -> Transform {
    let (mut width, mut height) = editing::dimensions(original.0, original.1, &ops[..index]);
    let mut transform = Transform::identity();
    for edit in &ops[index + 1..] {
        let next = match edit {
            Edit::Rotate => {
                std::mem::swap(&mut width, &mut height);
                Transform {
                    a: 0.,
                    b: -1.,
                    c: 1.,
                    d: 0.,
                    x: 1.,
                    y: 0.,
                }
            }
            Edit::FlipH => Transform {
                a: -1.,
                x: 1.,
                ..Transform::identity()
            },
            Edit::FlipV => Transform {
                d: -1.,
                y: 1.,
                ..Transform::identity()
            },
            Edit::Crop { x, y, w, h } => {
                let (left, top, crop_width, crop_height) =
                    editing::crop_bounds(width, height, *x, *y, *w, *h);
                let next = Transform {
                    a: width as f32 / crop_width as f32,
                    d: height as f32 / crop_height as f32,
                    x: -(left as f32) / crop_width as f32,
                    y: -(top as f32) / crop_height as f32,
                    b: 0.,
                    c: 0.,
                };
                width = crop_width;
                height = crop_height;
                next
            }
            _ => continue,
        };
        transform = transform.then(next);
    }
    transform
}

fn local_bounds(edit: &Edit, dimensions: (u32, u32)) -> Option<Rect> {
    match edit {
        Edit::Text {
            at,
            text,
            size,
            style,
            ..
        } => {
            let extent = editing::text_extent(text, *size, dimensions.0, dimensions.1, style.bold);
            Some(Rect {
                x: at.0,
                y: at.1,
                w: extent.0,
                h: extent.1,
            })
        }
        Edit::Arrow { from, to, .. } | Edit::Shape { from, to, .. } => {
            Some(Rect::between(*from, *to))
        }
        Edit::Stroke { points, .. } => {
            let first = *points.first()?;
            let (mut left, mut top) = first;
            let (mut right, mut bottom) = first;
            for point in points {
                left = left.min(point.0);
                right = right.max(point.0);
                top = top.min(point.1);
                bottom = bottom.max(point.1);
            }
            Some(Rect {
                x: left,
                y: top,
                w: (right - left).max(0.001),
                h: (bottom - top).max(0.001),
            })
        }
        _ => None,
    }
}

pub fn object_bounds(ops: &[Edit], index: usize, original: (u32, u32)) -> Option<Rect> {
    let edit = ops.get(index)?;
    let dimensions = editing::dimensions(original.0, original.1, &ops[..index]);
    let bounds = local_bounds(edit, dimensions)?;
    let transform = object_transform(ops, index, original);
    let points = bounds.corners().map(|p| transform.map(p));
    let left = points.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let top = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let right = points.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let bottom = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    Some(Rect {
        x: left,
        y: top,
        w: (right - left).max(0.001),
        h: (bottom - top).max(0.001),
    })
}

pub fn map_object(edit: &mut Edit, map: impl Fn(Point) -> Point, scale: f32) {
    match edit {
        Edit::Text { at, size, .. } => {
            *at = map(*at);
            *size = (*size * scale).clamp(0.005, 1.);
        }
        Edit::Arrow { from, to, .. } | Edit::Shape { from, to, .. } => {
            *from = map(*from);
            *to = map(*to);
        }
        Edit::Stroke { points, .. } => {
            for point in points {
                *point = map(*point);
            }
        }
        _ => {}
    }
}

pub fn hit_test(
    ops: &[Edit],
    original: (u32, u32),
    point: Point,
    tolerance: Point,
) -> Option<usize> {
    editing::annotation_indices(ops)
        .into_iter()
        .rev()
        .find(|&index| {
            // Use rendered segments, including both head legs, before any shaft bounds check.
            if let Edit::Arrow {
                from,
                to,
                width,
                head,
                ..
            } = &ops[index]
            {
                let size = editing::dimensions(original.0, original.1, &ops[..index]);
                let final_size = editing::dimensions(original.0, original.1, ops);
                let radius = width * size.0.min(size.1) as f32 / 2.;
                let tolerance = (
                    tolerance.0 + radius / final_size.0 as f32,
                    tolerance.1 + radius / final_size.1 as f32,
                );
                let transform = object_transform(ops, index, original);
                return editing::arrow_segments(size, *from, *to, *width, *head)
                    .into_iter()
                    .any(|(a, b)| {
                        let a = transform.map((a.0 / size.0 as f32, a.1 / size.1 as f32));
                        let b = transform.map((b.0 / size.0 as f32, b.1 / size.1 as f32));
                        let a = (a.0 / tolerance.0, a.1 / tolerance.1);
                        let b = (b.0 / tolerance.0, b.1 / tolerance.1);
                        let point = (point.0 / tolerance.0, point.1 / tolerance.1);
                        let delta = (b.0 - a.0, b.1 - a.1);
                        let length = delta.0 * delta.0 + delta.1 * delta.1;
                        let fraction = if length > 0. {
                            ((point.0 - a.0) * delta.0 + (point.1 - a.1) * delta.1) / length
                        } else {
                            0.
                        }
                        .clamp(0., 1.);
                        (point.0 - a.0 - fraction * delta.0)
                            .hypot(point.1 - a.1 - fraction * delta.1)
                            <= 1.5
                    });
            }
            object_bounds(ops, index, original)
                .is_some_and(|bounds| bounds.contains(point, tolerance))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrowhead_hit_area_matches_rendered_legs_after_geometry() {
        let mut ops = vec![Edit::Arrow {
            order: 0,
            from: (0.1, 0.5),
            to: (0.9, 0.5),
            width: 0.024,
            head: 3.,
            color: [255, 0, 0, 255],
        }];
        // 1000-square source: head length 288px, lower leg endpoint ~=647,638.
        let head = (0.9 - 0.288 * 0.5_f32.cos(), 0.5 + 0.288 * 0.5_f32.sin());
        assert_eq!(hit_test(&ops, (1000, 1000), head, (0.005, 0.005)), Some(0));
        assert_eq!(
            hit_test(&ops, (1000, 1000), (0.2, 0.65), (0.005, 0.005)),
            None
        );
        ops.push(Edit::Crop {
            x: 0.1,
            y: 0.1,
            w: 0.8,
            h: 0.8,
        });
        ops.push(Edit::Rotate);
        let transformed = object_transform(&ops, 0, (1000, 1000)).map(head);
        assert_eq!(
            hit_test(&ops, (1000, 1000), transformed, (0.005, 0.005)),
            Some(0)
        );
    }

    #[test]
    fn crop_ratio_and_boundaries() {
        let crop = crop_rect((0.8, 0.9), (0.1, 0.2), Some(1.));
        assert!((crop.w - crop.h).abs() < 0.0001);
        assert!(crop.x >= 0. && crop.y >= 0.);
        let moved = crop.moved((2., 2.));
        assert!(moved.x + moved.w <= 1. && moved.y + moved.h <= 1.);
    }
    #[test]
    fn hit_test_follows_layer_order_after_geometry() {
        let shape = |order| Edit::Shape {
            order,
            filled: true,
            from: (0.1, 0.1),
            to: (0.9, 0.9),
            ellipse: false,
            width: 0.01,
            color: [255, 0, 0, 255],
        };
        let mut edits = vec![shape(0), Edit::Rotate, shape(1)];
        assert_eq!(
            hit_test(&edits, (100, 80), (0.5, 0.5), (0.01, 0.01)),
            Some(2)
        );
        edits[0].set_order(2);
        assert_eq!(
            hit_test(&edits, (100, 80), (0.5, 0.5), (0.01, 0.01)),
            Some(0)
        );
    }

    #[test]
    fn annotation_coordinates_survive_crop_rotate_and_flip() {
        let ops = vec![
            Edit::Arrow {
                order: 0,
                head: 1.,
                from: (0.2, 0.3),
                to: (0.5, 0.6),
                width: 0.01,
                color: [0, 0, 0, 255],
            },
            Edit::Crop {
                x: 0.1,
                y: 0.1,
                w: 0.8,
                h: 0.8,
            },
            Edit::Rotate,
            Edit::FlipH,
        ];
        let transform = object_transform(&ops, 0, (1400, 900));
        let point = transform.map((0.2, 0.3));
        let restored = transform.inverse(point);
        assert!((restored.0 - 0.2).abs() < 0.0001 && (restored.1 - 0.3).abs() < 0.0001);
        assert_eq!(hit_test(&ops, (1400, 900), point, (0.02, 0.02)), Some(0));
        let mut moved = ops[0].clone();
        map_object(
            &mut moved,
            |p| {
                let p = transform.map(p);
                transform.inverse((p.0 + 0.1, p.1 - 0.05))
            },
            1.,
        );
        if let Edit::Arrow { from, .. } = moved {
            let actual = transform.map(from);
            assert!((actual.0 - point.0 - 0.1).abs() < 0.0001);
            assert!((actual.1 - point.1 + 0.05).abs() < 0.0001);
        } else {
            panic!("annotation kind changed");
        }
    }
}
