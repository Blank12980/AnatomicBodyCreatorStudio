//! Colours as they are shown, as light and by hue.

/// One channel for the display from linear light.
#[must_use]
pub fn encode(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// One channel of linear light from its value for the display.
#[must_use]
pub fn decode(display: f32) -> f32 {
    if display <= 0.040_45 {
        display / 12.92
    } else {
        ((display + 0.055) / 1.055).powf(2.4)
    }
}

#[must_use]
pub fn to_display(linear: [f32; 3]) -> [f32; 3] {
    linear.map(encode)
}

#[must_use]
pub fn to_linear(display: [f32; 3]) -> [f32; 3] {
    display.map(decode)
}

/// Hue in degrees below 360, saturation and value. Greys have no hue, they
/// get zero.
#[must_use]
pub fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let value = r.max(g).max(b);
    let range = value - r.min(g).min(b);
    if range <= 0.0 {
        return [0.0, 0.0, value];
    }
    let sector = if value == r {
        (g - b) / range
    } else if value == g {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    [(sector * 60.0).rem_euclid(360.0), range / value, value]
}

#[must_use]
pub fn from_hsv([hue, saturation, value]: [f32; 3]) -> [f32; 3] {
    let sector = hue.rem_euclid(360.0) / 60.0;
    [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + sector) % 6.0;
        value * (1.0 - saturation * k.min(4.0 - k).clamp(0.0, 1.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3], limit: f32) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < limit)
    }

    #[test]
    fn known_colours_have_known_hues() {
        for (rgb, hsv) in [
            ([1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
            ([1.0, 1.0, 0.0], [60.0, 1.0, 1.0]),
            ([0.0, 0.5, 0.0], [120.0, 1.0, 0.5]),
            ([0.5, 1.0, 1.0], [180.0, 0.5, 1.0]),
            ([0.0, 0.0, 1.0], [240.0, 1.0, 1.0]),
            ([1.0, 0.0, 1.0], [300.0, 1.0, 1.0]),
            ([0.25, 0.25, 0.25], [0.0, 0.0, 0.25]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ] {
            assert!(close(to_hsv(rgb), hsv, 1e-4), "{rgb:?} {:?}", to_hsv(rgb));
            assert!(close(from_hsv(hsv), rgb, 1e-5), "{hsv:?}");
        }
        assert!(close(from_hsv([360.0, 1.0, 1.0]), [1.0, 0.0, 0.0], 1e-5));
        // Half of the light looks lighter than a half on a display.
        assert!((to_display([0.5; 3])[0] - 0.7354).abs() < 1e-4);
        assert_eq!(to_display([0.0; 3]), [0.0; 3]);
    }

    #[test]
    fn every_colour_survives_the_way_to_the_sliders_and_back() {
        let steps = 12;
        for i in 0..=steps {
            for j in 0..=steps {
                for k in 0..=steps {
                    let c = [i, j, k].map(|v| v as f32 / steps as f32);
                    let shown = to_display(c);
                    let hsv = to_hsv(shown);
                    assert!((0.0..360.0).contains(&hsv[0]));
                    assert!(close(to_linear(from_hsv(hsv)), c, 2e-4), "{c:?}");
                }
            }
        }
    }

    #[test]
    fn a_faint_colour_keeps_its_hue() {
        for hue in [5.0, 77.0, 213.0, 341.0] {
            let faint = to_linear(from_hsv([hue, 0.01, 0.02]));
            assert!((to_hsv(to_display(faint))[0] - hue).abs() < 0.5, "{hue}");
        }
    }
}
