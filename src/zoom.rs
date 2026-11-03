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

pub(crate) fn slider_position(scale: f32) -> f32 {
    ((scale.clamp(0.02, 16.) / 0.02).ln() / 800_f32.ln() * 100.).clamp(0., 100.)
}

pub(crate) fn slider_scale(position: f32) -> f32 {
    (0.02 * 800_f32.powf(position.clamp(0., 100.) / 100.)).clamp(0.02, 16.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_is_logarithmic_bounded_and_reversible() {
        assert_eq!(slider_scale(-1.), 0.02);
        assert_eq!(slider_scale(101.), 16.);
        for scale in [0.02, 0.25, 0.5, 1., 2., 8., 16.] {
            assert!((slider_scale(slider_position(scale)) - scale).abs() < 0.0001);
        }
        let first = slider_position(0.5) - slider_position(0.25);
        let second = slider_position(2.) - slider_position(1.);
        assert!((first - second).abs() < 0.0001);
    }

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
