//! Discrete zoom stops and validation shared by toolbar and keyboard controls.
const STOPS: &[f32] = &[0.02, 0.05, 0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 4., 8., 16.];

pub(crate) fn step(current: f32, direction: i32) -> f32 {
    if direction > 0 {
        STOPS
            .iter()
            .copied()
            .find(|value| *value > current + 0.00001)
            .unwrap_or(16.)
    } else {
        STOPS
            .iter()
            .copied()
            .rev()
            .find(|value| *value < current - 0.00001)
            .unwrap_or(0.02)
    }
}

pub(crate) fn parse_percentage(text: &str) -> Option<f32> {
    let text = text.trim();
    let percent = text
        .strip_suffix('%')
        .unwrap_or(text)
        .trim()
        .parse::<f32>()
        .ok()?;
    (percent.is_finite() && (2. ..=1600.).contains(&percent)).then_some(percent / 100.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_select_adjacent_presets_from_fit_and_exact_scales() {
        assert_eq!(step(0.69, 1), 0.75);
        assert_eq!(step(0.69, -1), 0.5);
        for pair in STOPS.windows(2) {
            assert_eq!(step(pair[0], 1), pair[1]);
            assert_eq!(step(pair[1], -1), pair[0]);
        }
        assert_eq!(step(16., 1), 16.);
        assert_eq!(step(0.02, -1), 0.02);
    }

    #[test]
    fn custom_zoom_accepts_fractions_and_rejects_invalid_ranges() {
        assert_eq!(parse_percentage(" 62.5 % "), Some(0.625));
        assert_eq!(parse_percentage("2"), Some(0.02));
        assert_eq!(parse_percentage("1600"), Some(16.));
        for text in [
            "", "hello", "NaN", "inf", "-1", "0", "1.99", "1600.1", "100%%",
        ] {
            assert_eq!(parse_percentage(text), None, "{text}");
        }
    }
}
