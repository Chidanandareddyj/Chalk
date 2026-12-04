//! Centralised timing constants for the UX fixes (Fix 1, 2 and 3).
//! Every duration is in milliseconds unless noted, so all values can be tuned
//! from one place.

/// How long the puck stays idle (no drag, no hover) before auto-hiding (8 s).
pub const AUTO_HIDE_IDLE_MS: u64 = 8000;
/// How long the welcome card stays up before auto-hiding (12 s).
pub const WELCOME_CARD_MS: u64 = 12000;
/// The short hint-card auto-hide (4 s) - kept separate from the welcome card.
pub const HINT_CARD_MS: u64 = 4000;
/// Puck slide-out / slide-in duration when showing/hiding (150 ms).
pub const PUCK_SLIDE_MS: u16 = 150;
/// Puck initial slide-in from its corner on first run (250 ms, ease-out).
pub const PUCK_ENTRY_MS: u16 = 250;
/// Puck yellow lift-ring pulse duration for two pulses (ms).
pub const PUCK_PULSE_MS: u16 = 600;
/// Wheel open fan-out duration (~160 ms total, ~20 ms per tile).
pub const WHEEL_OPEN_MS: u16 = 160;
/// Wheel collapse duration on cancel (~120 ms).
pub const WHEEL_COLLAPSE_MS: u16 = 120;
/// Hysteresis for choosing a tile by angle (8 deg) so the highlight
/// doesn't flicker between neighbours.
pub const TILE_HYSTERESIS_DEG: f32 = 8.0;
/// Radius of the invisible drag catch zone around the corner (about 220 px
/// at 96 DPI, scaled by DPI).
pub const CATCH_ZONE_PX: f32 = 220.0;
/// Distance from the cursor entry point to the nearest tile (60-80 px).
pub const TILE_ENTRY_DISTANCE_PX: f32 = 70.0;
/// Global shortcut that toggles the puck shown/hidden (Ctrl+Alt+C).
pub const GLOBAL_SHORTCUT: &str = "Control+Alt+C";
/// How long the welcome toast stays visible.
pub const WELCOME_TOAST_MS: u64 = 5000;
