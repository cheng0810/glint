//! Normalized crop bounds and pointer geometry; no image buffers.
pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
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

/// Where the pixels of a picture went after it was turned, flipped or cropped, but not scaled.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    origin: Point,
    right: Point,
    down: Point,
}

impl Placement {
    /// Learned from where `carry` takes the origin and one pixel to the right and down.
    pub fn new(carry: impl Fn(Point) -> Point) -> Self {
        // Far apart, so that rounding does not tilt the directions.
        const FAR: f32 = 1000.;
        let origin = carry((0., 0.));
        let toward = |(x, y): Point| ((x - origin.0) / FAR, (y - origin.1) / FAR);
        Self {
            origin,
            right: toward(carry((FAR, 0.))),
            down: toward(carry((0., FAR))),
        }
    }

    pub fn forward(self, (x, y): Point) -> Point {
        (
            self.origin.0 + self.right.0 * x + self.down.0 * y,
            self.origin.1 + self.right.1 * x + self.down.1 * y,
        )
    }

    pub fn back(self, (x, y): Point) -> Point {
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        (
            x * self.right.0 + y * self.right.1,
            x * self.down.0 + y * self.down.1,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_ratio_and_boundaries() {
        let crop = crop_rect((0.8, 0.9), (0.1, 0.2), Some(1.));
        assert!((crop.w - crop.h).abs() < 0.0001);
        assert!(crop.x >= 0. && crop.y >= 0.);
        let moved = crop.moved((2., 2.));
        assert!(moved.x + moved.w <= 1. && moved.y + moved.h <= 1.);
    }
}
