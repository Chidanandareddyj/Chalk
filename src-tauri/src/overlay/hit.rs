//! Wheel hit-test. See SPEC.md §8.3.
//!
//! Angles use the same screen-space convention as the painter: Direct2D y grows
//! down, so `atan2(dy, dx)` is -90° at 12 o'clock, 0° at 3 o'clock, 90° at
//! 6 o'clock and ±180° at 9 o'clock.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Hub,
    Gap,
    Tile(usize),
}

/// Hit-test a point in wheel-centre space against `n` tiles.
///
/// `start_deg` is the centre of tile 0, `r0` the hub radius and `r1` the resting
/// outer radius. The active tile is drawn at `r1 + 12`, but hit-testing uses the
/// resting `r1` so a grown tile does not steal its neighbour's hover
/// (SPEC.md §8.3).
#[allow(clippy::too_many_arguments)] // Mirrors SPEC.md §8.3's signature.
pub fn hit_test(
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    n: usize,
    start_deg: f32,
    r0: f32,
    r1: f32,
) -> Hit {
    let dx = x - cx;
    let dy = y - cy;
    let r = dx.hypot(dy);

    if r < r0 {
        return Hit::Hub;
    }
    if r > r1 || n == 0 {
        return Hit::Gap;
    }

    let deg = dy.atan2(dx).to_degrees();
    let sweep = 360.0 / n as f32;
    let gap = 2.0;
    let half_fill = sweep / 2.0 - gap;

    for i in 0..n {
        let center = start_deg + i as f32 * sweep;
        // Shortest signed angular distance, wrapped to -180..=180.
        let dist = (deg - center + 540.0).rem_euclid(360.0) - 180.0;
        if dist.abs() <= half_fill {
            return Hit::Tile(i);
        }
    }

    Hit::Gap
}

#[cfg(test)]
mod tests {
    use super::{Hit, hit_test};

    const R0: f32 = 98.0;
    const R1: f32 = 214.0;

    /// Hit at `deg`, `r` DIPs from the wheel centre at the origin.
    fn hit(n: usize, start: f32, deg: f32, r: f32) -> Hit {
        let rad = deg.to_radians();
        hit_test(r * rad.cos(), r * rad.sin(), 0.0, 0.0, n, start, R0, R1)
    }

    #[test]
    fn image_wheel_tiles() {
        let n = 8;
        let start = -90.0;
        let r = 150.0;

        assert_eq!(hit(n, start, -90.0, r), Hit::Tile(0)); // 12:00 JPG
        assert_eq!(hit(n, start, -45.0, r), Hit::Tile(1)); // 1:30 PDF
        assert_eq!(hit(n, start, 0.0, r), Hit::Tile(2)); // 3:00 WebP
        assert_eq!(hit(n, start, 45.0, r), Hit::Tile(3)); // 4:30 Compress
        assert_eq!(hit(n, start, 90.0, r), Hit::Tile(4)); // 6:00 More
        assert_eq!(hit(n, start, 135.0, r), Hit::Tile(5)); // 7:30 1 MB
        assert_eq!(hit(n, start, 180.0, r), Hit::Tile(6)); // 9:00 100 KB
        assert_eq!(hit(n, start, -135.0, r), Hit::Tile(7)); // 10:30 50 KB
        assert_eq!(hit(n, start, 225.0, r), Hit::Tile(7)); // same as -135°
    }

    #[test]
    fn image_wheel_gap_hub_outside() {
        let n = 8;
        let start = -90.0;

        // Halfway between the JPG and PDF tiles.
        assert_eq!(hit(n, start, -67.5, 150.0), Hit::Gap);
        assert_eq!(hit(n, start, 0.0, 50.0), Hit::Hub);
        assert_eq!(hit_test(0.0, 0.0, 0.0, 0.0, n, start, R0, R1), Hit::Hub);
        assert_eq!(hit(n, start, 0.0, 215.0), Hit::Gap);
    }

    #[test]
    fn word_wheel_tiles() {
        let n = 6;
        let start = -210.0;
        let r = 150.0;

        assert_eq!(hit(n, start, 150.0, r), Hit::Tile(0)); // 8:00 PDF
        assert_eq!(hit(n, start, -150.0, r), Hit::Tile(1)); // 10:00 Text
        assert_eq!(hit(n, start, -90.0, r), Hit::Tile(2)); // 12:00 HTML
        assert_eq!(hit(n, start, -30.0, r), Hit::Tile(3)); // 2:00 PNG
        assert_eq!(hit(n, start, 30.0, r), Hit::Tile(4)); // 4:00 ZIP
        assert_eq!(hit(n, start, 90.0, r), Hit::Tile(5)); // 6:00 More
    }

    #[test]
    fn word_wheel_gap_hub_outside() {
        let n = 6;
        let start = -210.0;

        // Halfway between the PDF and Text tiles.
        assert_eq!(hit(n, start, 180.0, 150.0), Hit::Gap);
        assert_eq!(hit(n, start, 0.0, 50.0), Hit::Hub);
        assert_eq!(hit_test(0.0, 0.0, 0.0, 0.0, n, start, R0, R1), Hit::Hub);
        assert_eq!(hit(n, start, 0.0, 215.0), Hit::Gap);
    }
}
