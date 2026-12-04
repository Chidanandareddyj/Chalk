//! Wheel hit-test. See SPEC.md §8.3.
//!
//! Angles use the same screen-space convention as the painter: Direct2D y grows
//! down, so `atan2(dy, dx)` is -90° at 12 o'clock, 0° at 3 o'clock, 90° at
//! 6 o'clock and ±180° at 9 o'clock.

/// Legacy sector hit-test kept for tests that pin the old layout; production
/// selection uses `select_tile` (angle-nearest, no gap dead-zone).
#[cfg(test)]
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
#[cfg(test)]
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

/// Shortest signed angular distance in degrees, wrapped to -180..=180.
fn angle_delta_deg(a: f32, b: f32) -> f32 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

/// Centre angle of tile `i` in the same screen-space convention as `hit_test`.
pub fn tile_center_deg(n: usize, start_deg: f32, i: usize) -> f32 {
    start_deg + i as f32 * (360.0 / n.max(1) as f32)
}

/// Angle-based tile selection used for hover and drop (Fix 3).
///
/// `dx`/`dy` are the cursor offset from the wheel centre in DIPs. Returns the
/// index of the tile whose centre angle is closest to the cursor angle, or
/// `None` inside the hub (`r <= r0`) or outside the ring (`r > r1`). There is
/// no angular dead zone: every point in the ring maps to a tile.
///
/// `prev` is the previously selected index. Hysteresis keeps `prev` until a
/// neighbour beats it by more than `hysteresis_deg`, so the highlight does not
/// flicker on the boundary between two tiles.
#[allow(clippy::too_many_arguments)]
pub fn select_tile(
    dx: f32,
    dy: f32,
    n: usize,
    start_deg: f32,
    prev: Option<usize>,
    hysteresis_deg: f32,
    r0: f32,
    r1: f32,
) -> Option<usize> {
    let r = dx.hypot(dy);
    if n == 0 || r <= r0 || r > r1 {
        return None;
    }

    let deg = dy.atan2(dx).to_degrees();
    let mut best = 0usize;
    let mut best_dist = f32::INFINITY;
    for i in 0..n {
        let dist = angle_delta_deg(deg, tile_center_deg(n, start_deg, i)).abs();
        if dist < best_dist {
            best_dist = dist;
            best = i;
        }
    }

    if let Some(p) = prev
        && p < n
        && p != best
    {
        let prev_dist = angle_delta_deg(deg, tile_center_deg(n, start_deg, p)).abs();
        if prev_dist <= best_dist + hysteresis_deg {
            return Some(p);
        }
    }

    Some(best)
}

#[cfg(test)]
mod tests {
    use super::{Hit, angle_delta_deg, hit_test, select_tile, tile_center_deg};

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

    /// Cursor offset in DIPs at `deg`, `r` from the wheel centre.
    fn dip_at(deg: f32, r: f32) -> (f32, f32) {
        let rad = deg.to_radians();
        (r * rad.cos(), r * rad.sin())
    }

    #[test]
    fn select_tile_picks_nearest_angle_without_gaps() {
        let n = 8;
        let start = -90.0;
        let r = 150.0;

        // Tile centres.
        for i in 0..n {
            let (x, y) = dip_at(tile_center_deg(n, start, i), r);
            assert_eq!(
                select_tile(x, y, n, start, None, 8.0, R0, R1),
                Some(i),
                "tile {i}"
            );
        }

        // The old sector gap at -67.5° now resolves to a neighbour.
        let (x, y) = dip_at(-67.5, r);
        assert!(select_tile(x, y, n, start, None, 8.0, R0, R1).is_some());
    }

    #[test]
    fn select_tile_hub_and_outside_are_none() {
        let n = 8;
        let start = -90.0;
        assert_eq!(select_tile(0.0, 0.0, n, start, None, 8.0, R0, R1), None);
        let (x, y) = dip_at(0.0, 50.0);
        assert_eq!(select_tile(x, y, n, start, None, 8.0, R0, R1), None);
        let (x, y) = dip_at(0.0, 215.0);
        assert_eq!(select_tile(x, y, n, start, None, 8.0, R0, R1), None);
        // Exactly on the inner radius still counts as the hub edge.
        let (x, y) = dip_at(0.0, R0);
        assert_eq!(select_tile(x, y, n, start, None, 8.0, R0, R1), None);
        // Exactly on the outer radius still selects.
        let (x, y) = dip_at(0.0, R1);
        assert!(select_tile(x, y, n, start, None, 8.0, R0, R1).is_some());
    }

    #[test]
    fn select_tile_hysteresis_holds_across_boundary() {
        let n = 8;
        let start = -90.0;
        let r = 150.0;

        // Tile 0 centre -90°, tile 1 centre -45°; boundary at -67.5°.
        // Just past the boundary toward tile 1 the raw nearest is 1, but with
        // tile 0 as previous the 8° hysteresis keeps 0 until tile 1 wins by
        // more than 8°.
        let (x, y) = dip_at(-65.0, r);
        assert_eq!(
            select_tile(x, y, n, start, Some(0), 8.0, R0, R1),
            Some(0),
            "hysteresis holds tile 0 just past the boundary"
        );
        // Well into tile 1's half the switch happens.
        let (x, y) = dip_at(-60.0, r);
        assert_eq!(select_tile(x, y, n, start, Some(0), 8.0, R0, R1), Some(1));
        // Without a previous tile the boundary is a clean midpoint.
        let (x, y) = dip_at(-65.0, r);
        assert_eq!(select_tile(x, y, n, start, None, 8.0, R0, R1), Some(1));
    }

    #[test]
    fn select_tile_wraps_across_180_degrees() {
        let n = 8;
        let start = -90.0;
        let r = 150.0;
        // Tile 7 centre is -135° (== 225°); the boundary with tile 6 (180°)
        // is at 202.5°, so 215° resolves to tile 7 through the wrap.
        let (x, y) = dip_at(215.0, r);
        assert_eq!(select_tile(x, y, n, start, None, 8.0, R0, R1), Some(7));
        assert_eq!(angle_delta_deg(215.0, -135.0).abs(), 10.0);
    }

    #[test]
    fn tile_center_deg_matches_paint_layout() {
        assert_eq!(tile_center_deg(8, -90.0, 0), -90.0);
        assert_eq!(tile_center_deg(8, -90.0, 6), 180.0);
        assert_eq!(tile_center_deg(6, -210.0, 5), 90.0);
    }
}
