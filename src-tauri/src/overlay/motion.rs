//! Pure state machine for puck idle auto-hide, sliver slide, and welcome entrance.
//!
//! Kept free of Win32 HWND dependencies so every transition (8 s idle tuck,
//! 150 ms hover/drag slide-out, 250 ms welcome entry + double yellow pulse,
//! reduced-motion snap, Pause/Hide suppression) can be unit-tested directly.

use crate::ux_timing::{
    AUTO_HIDE_IDLE_MS, PUCK_ENTRY_MS, PUCK_PULSE_MS, PUCK_SLIDE_MS, WELCOME_CARD_MS,
};

/// Visual/positional animation phase of the corner puck.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionPhase {
    /// Resting at full inset in the active corner.
    Shown,
    /// First-run / "Show me how" slide-in from off-edge (`PUCK_ENTRY_MS`).
    WelcomeSlideIn { elapsed_ms: u32 },
    /// Two yellow lift-ring pulses after the welcome slide-in (`PUCK_PULSE_MS`).
    WelcomePulse { elapsed_ms: u32 },
    /// Sliding out from the edge sliver back to the resting corner (`PUCK_SLIDE_MS`).
    SlidingOut { elapsed_ms: u32, from_tuck: f32 },
    /// Sliding into the screen edge until only the 6 px sliver shows (`PUCK_SLIDE_MS`).
    SlidingToSliver { elapsed_ms: u32, from_tuck: f32 },
    /// Tucked into the screen edge, showing only the 6 px yellow sliver.
    Sliver,
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Pure timer/animation controller for the puck window.
#[derive(Debug, Clone)]
pub struct PuckMotion {
    visible: bool,
    user_hidden: bool,
    auto_hide_enabled: bool,
    animations_enabled: bool,
    hovering: bool,
    dragging: bool,
    idle_elapsed_ms: u64,
    welcome_hold_ms: u64,
    phase: MotionPhase,
}

impl Default for PuckMotion {
    fn default() -> Self {
        Self::new(true)
    }
}

impl PuckMotion {
    pub fn new(animations_enabled: bool) -> Self {
        Self {
            visible: true,
            user_hidden: false,
            auto_hide_enabled: false,
            animations_enabled,
            hovering: false,
            dragging: false,
            idle_elapsed_ms: 0,
            welcome_hold_ms: 0,
            phase: MotionPhase::Shown,
        }
    }

    #[cfg(test)]
    pub fn phase(&self) -> MotionPhase {
        self.phase
    }

    /// True when the puck window should be visible (not paused and not user-hidden).
    pub fn is_shown_to_user(&self) -> bool {
        self.visible && !self.user_hidden
    }

    /// True when the puck and catch zone are allowed to accept file drops.
    pub fn accepts_drops(&self) -> bool {
        self.is_shown_to_user()
    }

    /// True while a frame-paced slide or pulse animation is in flight.
    pub fn is_animating(&self) -> bool {
        matches!(
            self.phase,
            MotionPhase::WelcomeSlideIn { .. }
                | MotionPhase::WelcomePulse { .. }
                | MotionPhase::SlidingOut { .. }
                | MotionPhase::SlidingToSliver { .. }
        )
    }

    /// Normalized tuck position in `0.0..=1.0` (`0.0` = resting, `1.0` = 6 px sliver).
    pub fn tuck_factor(&self) -> f32 {
        match self.phase {
            MotionPhase::Shown
            | MotionPhase::WelcomeSlideIn { .. }
            | MotionPhase::WelcomePulse { .. } => 0.0,
            MotionPhase::Sliver => 1.0,
            MotionPhase::SlidingToSliver {
                elapsed_ms,
                from_tuck,
            } => {
                let p = ease_out_cubic(elapsed_ms as f32 / f32::from(PUCK_SLIDE_MS.max(1)));
                from_tuck + (1.0 - from_tuck) * p
            }
            MotionPhase::SlidingOut {
                elapsed_ms,
                from_tuck,
            } => {
                let p = ease_out_cubic(elapsed_ms as f32 / f32::from(PUCK_SLIDE_MS.max(1)));
                from_tuck * (1.0 - p)
            }
        }
    }

    /// Normalized off-screen entry offset in `0.0..=1.0` (`1.0` = hidden off-edge, `0.0` = resting).
    pub fn entry_factor(&self) -> f32 {
        match self.phase {
            MotionPhase::WelcomeSlideIn { elapsed_ms } => {
                1.0 - ease_out_cubic(elapsed_ms as f32 / f32::from(PUCK_ENTRY_MS.max(1)))
            }
            _ => 0.0,
        }
    }

    /// True while tucked or sliding into the edge sliver (renders the yellow sliver rim).
    pub fn is_sliver_visual(&self) -> bool {
        matches!(
            self.phase,
            MotionPhase::Sliver | MotionPhase::SlidingToSliver { .. }
        )
    }

    /// True during the two lit halves of the welcome double-pulse (`PUCK_PULSE_MS`).
    pub fn welcome_ring_lit(&self) -> bool {
        let MotionPhase::WelcomePulse { elapsed_ms } = self.phase else {
            return false;
        };
        let total = u32::from(PUCK_PULSE_MS.max(4));
        let quarter = total / 4;
        if quarter == 0 {
            return false;
        }
        let slot = elapsed_ms / quarter;
        matches!(slot, 0 | 2)
    }

    pub fn set_animations_enabled(&mut self, enabled: bool) {
        self.animations_enabled = enabled;
        if !enabled {
            match self.phase {
                MotionPhase::WelcomeSlideIn { .. } => {
                    self.phase = MotionPhase::WelcomePulse { elapsed_ms: 0 };
                }
                MotionPhase::SlidingOut { .. } => {
                    self.phase = MotionPhase::Shown;
                }
                MotionPhase::SlidingToSliver { .. } => {
                    self.phase = MotionPhase::Sliver;
                }
                MotionPhase::Shown | MotionPhase::WelcomePulse { .. } | MotionPhase::Sliver => {}
            }
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.set_visibility_gates(visible, self.user_hidden);
    }

    pub fn set_user_hidden(&mut self, user_hidden: bool) {
        self.set_visibility_gates(self.visible, user_hidden);
    }

    pub fn set_visibility_gates(&mut self, visible: bool, user_hidden: bool) {
        let was_shown = self.is_shown_to_user();
        self.visible = visible;
        self.user_hidden = user_hidden;
        self.idle_elapsed_ms = 0;
        if !self.is_shown_to_user() {
            self.hovering = false;
            self.phase = MotionPhase::Shown;
        } else if !was_shown {
            self.phase = MotionPhase::Shown;
        }
    }

    pub fn set_auto_hide(&mut self, enabled: bool) {
        self.auto_hide_enabled = enabled;
        self.idle_elapsed_ms = 0;
        if !enabled {
            self.wake_to_shown();
        }
    }

    pub fn set_hovering(&mut self, hovering: bool) {
        self.hovering = hovering;
        self.idle_elapsed_ms = 0;
        self.welcome_hold_ms = 0;
        if hovering {
            self.wake_to_shown();
        }
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        // Only the start of a drag resets the idle countdown. The 1 Hz
        // auto-hide pump polls `set_dragging(false)` every tick; resetting
        // there would hold the idle timer at zero and the puck would
        // never tuck into the sliver.
        if dragging && !self.dragging {
            self.idle_elapsed_ms = 0;
            self.welcome_hold_ms = 0;
        }
        self.dragging = dragging;
        if dragging {
            self.wake_to_shown();
        }
    }

    /// Wake a tucked puck (second launch asking for the hint card): reset
    /// the idle countdown and slide back out to the resting corner.
    pub fn wake(&mut self) {
        self.idle_elapsed_ms = 0;
        self.welcome_hold_ms = 0;
        self.wake_to_shown();
    }

    pub fn start_welcome(&mut self) {
        self.idle_elapsed_ms = 0;
        if !self.is_shown_to_user() || self.dragging {
            return;
        }
        self.welcome_hold_ms = WELCOME_CARD_MS;
        if self.animations_enabled {
            self.phase = MotionPhase::WelcomeSlideIn { elapsed_ms: 0 };
        } else {
            self.phase = MotionPhase::WelcomePulse { elapsed_ms: 0 };
        }
    }

    /// Advances the idle timer by `dt_ms`. Returns `true` if a tuck transition started.
    pub fn tick_idle(&mut self, dt_ms: u64) -> bool {
        if !self.is_shown_to_user()
            || !self.auto_hide_enabled
            || self.hovering
            || self.dragging
            || !matches!(self.phase, MotionPhase::Shown)
        {
            return false;
        }
        if self.welcome_hold_ms > 0 {
            self.welcome_hold_ms = self.welcome_hold_ms.saturating_sub(dt_ms);
            return false;
        }
        self.idle_elapsed_ms = self.idle_elapsed_ms.saturating_add(dt_ms);
        if self.idle_elapsed_ms < AUTO_HIDE_IDLE_MS {
            return false;
        }
        self.idle_elapsed_ms = 0;
        if self.animations_enabled {
            self.phase = MotionPhase::SlidingToSliver {
                elapsed_ms: 0,
                from_tuck: 0.0,
            };
        } else {
            self.phase = MotionPhase::Sliver;
        }
        true
    }

    /// Advances any running slide or pulse animation by `dt_ms`.
    /// Returns `true` while still animating.
    pub fn tick_anim(&mut self, dt_ms: u32) -> bool {
        match self.phase {
            MotionPhase::Shown | MotionPhase::Sliver => false,
            MotionPhase::WelcomeSlideIn { elapsed_ms } => {
                let next = elapsed_ms.saturating_add(dt_ms);
                if next >= u32::from(PUCK_ENTRY_MS) {
                    self.phase = MotionPhase::WelcomePulse { elapsed_ms: 0 };
                } else {
                    self.phase = MotionPhase::WelcomeSlideIn { elapsed_ms: next };
                }
                true
            }
            MotionPhase::WelcomePulse { elapsed_ms } => {
                let next = elapsed_ms.saturating_add(dt_ms);
                if next >= u32::from(PUCK_PULSE_MS) {
                    self.phase = MotionPhase::Shown;
                    self.idle_elapsed_ms = 0;
                    false
                } else {
                    self.phase = MotionPhase::WelcomePulse { elapsed_ms: next };
                    true
                }
            }
            MotionPhase::SlidingToSliver {
                elapsed_ms,
                from_tuck,
            } => {
                let next = elapsed_ms.saturating_add(dt_ms);
                if next >= u32::from(PUCK_SLIDE_MS) {
                    self.phase = MotionPhase::Sliver;
                    false
                } else {
                    self.phase = MotionPhase::SlidingToSliver {
                        elapsed_ms: next,
                        from_tuck,
                    };
                    true
                }
            }
            MotionPhase::SlidingOut {
                elapsed_ms,
                from_tuck,
            } => {
                let next = elapsed_ms.saturating_add(dt_ms);
                if next >= u32::from(PUCK_SLIDE_MS) {
                    self.phase = MotionPhase::Shown;
                    self.idle_elapsed_ms = 0;
                    false
                } else {
                    self.phase = MotionPhase::SlidingOut {
                        elapsed_ms: next,
                        from_tuck,
                    };
                    true
                }
            }
        }
    }

    fn wake_to_shown(&mut self) {
        if !self.is_shown_to_user() {
            return;
        }
        match self.phase {
            MotionPhase::Sliver | MotionPhase::SlidingToSliver { .. } => {
                let current_tuck = self.tuck_factor();
                if self.animations_enabled {
                    self.phase = MotionPhase::SlidingOut {
                        elapsed_ms: 0,
                        from_tuck: current_tuck,
                    };
                } else {
                    self.phase = MotionPhase::Shown;
                }
            }
            MotionPhase::Shown
            | MotionPhase::WelcomeSlideIn { .. }
            | MotionPhase::WelcomePulse { .. }
            | MotionPhase::SlidingOut { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_eight_seconds_tucks_into_sliver_and_hover_wakes_it() {
        let mut m = PuckMotion::new(true);
        m.set_auto_hide(true);

        // 7 s idle stays shown.
        assert!(!m.tick_idle(7000));
        assert_eq!(m.phase(), MotionPhase::Shown);
        assert_eq!(m.tuck_factor(), 0.0);

        // Crossing 8 s starts the 150 ms slide to sliver.
        assert!(m.tick_idle(1000));
        assert!(matches!(m.phase(), MotionPhase::SlidingToSliver { .. }));
        assert!(m.is_sliver_visual());

        // Complete the 150 ms slide.
        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Sliver);
        assert!((m.tuck_factor() - 1.0).abs() < 1e-6);

        // Hovering the sliver wakes it back out over 150 ms.
        m.set_hovering(true);
        assert!(matches!(m.phase(), MotionPhase::SlidingOut { .. }));
        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Shown);
        assert_eq!(m.tuck_factor(), 0.0);
    }

    #[test]
    fn idle_pump_polling_not_dragging_still_tucks_and_wake_slides_out() {
        // Mirrors `pump_auto_hide`: `set_dragging(false)` is polled every
        // second tick before `tick_idle`. That poll must not restart the
        // idle countdown, or the 8 s tuck could never fire.
        let mut m = PuckMotion::new(true);
        m.set_auto_hide(true);

        for _ in 0..7 {
            m.set_dragging(false);
            assert!(!m.tick_idle(1000));
        }
        m.set_dragging(false);
        assert!(m.tick_idle(1000)); // 8 s: tuck starts
        assert!(matches!(m.phase(), MotionPhase::SlidingToSliver { .. }));

        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Sliver);

        // A second launch (hint request) wakes the tucked puck back out.
        m.wake();
        assert!(matches!(m.phase(), MotionPhase::SlidingOut { .. }));
        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Shown);
    }

    #[test]
    fn hover_and_drag_prevent_auto_hide_and_drag_wakes_sliver() {
        let mut m = PuckMotion::new(true);
        m.set_auto_hide(true);

        // Hovering keeps the puck open past 8 s.
        m.set_hovering(true);
        assert!(!m.tick_idle(20_000));
        assert_eq!(m.phase(), MotionPhase::Shown);

        // Leaving resets the countdown to zero.
        m.set_hovering(false);
        assert!(!m.tick_idle(7500));
        assert_eq!(m.phase(), MotionPhase::Shown);
        assert!(m.tick_idle(500));
        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Sliver);

        // Starting a file drag wakes the sliver back out.
        m.set_dragging(true);
        assert!(matches!(m.phase(), MotionPhase::SlidingOut { .. }));
        assert!(!m.tick_anim(u32::from(PUCK_SLIDE_MS)));
        assert_eq!(m.phase(), MotionPhase::Shown);

        // Dragging prevents idle tuck even after 8 s.
        assert!(!m.tick_idle(12_000));
        assert_eq!(m.phase(), MotionPhase::Shown);
    }

    #[test]
    fn welcome_slides_in_250ms_then_pulses_twice_without_hiding() {
        let mut m = PuckMotion::new(true);
        m.set_auto_hide(true);
        m.start_welcome();

        assert!(matches!(m.phase(), MotionPhase::WelcomeSlideIn { .. }));
        assert!((m.entry_factor() - 1.0).abs() < 1e-6);

        // Auto-hide does not interrupt welcome during slide/pulse or 12 s card hold.
        assert!(!m.tick_idle(20_000));

        // Halfway through entry, puck is easing inward.
        assert!(m.tick_anim(125));
        assert!(m.entry_factor() > 0.0 && m.entry_factor() < 0.5);

        // Finish 250 ms entry -> starts double pulse.
        assert!(m.tick_anim(125));
        assert_eq!(m.phase(), MotionPhase::WelcomePulse { elapsed_ms: 0 });
        assert_eq!(m.entry_factor(), 0.0);

        // Pulse 1 ON (0..150), OFF (150..300), Pulse 2 ON (300..450), OFF (450..600).
        assert!(m.welcome_ring_lit());
        assert!(m.tick_anim(160));
        assert!(!m.welcome_ring_lit());
        assert!(m.tick_anim(150));
        assert!(m.welcome_ring_lit());
        assert!(m.tick_anim(150));
        assert!(!m.welcome_ring_lit());
        assert!(!m.tick_anim(140));
        assert_eq!(m.phase(), MotionPhase::Shown);

        // Still held while the 12 s welcome card stays visible, then tucks 8 s later.
        assert!(!m.tick_idle(WELCOME_CARD_MS));
        assert!(!m.tick_idle(AUTO_HIDE_IDLE_MS - 1));
        assert!(m.tick_idle(1));
        assert!(matches!(m.phase(), MotionPhase::SlidingToSliver { .. }));
    }

    #[test]
    fn reduced_motion_snaps_without_intermediate_slide_frames() {
        let mut m = PuckMotion::new(false);
        m.set_auto_hide(true);

        assert!(m.tick_idle(AUTO_HIDE_IDLE_MS));
        assert_eq!(m.phase(), MotionPhase::Sliver);
        assert!(!m.is_animating());

        m.set_hovering(true);
        assert_eq!(m.phase(), MotionPhase::Shown);
        assert!(!m.is_animating());

        // Welcome skips the slide-in when animations are off.
        m.set_hovering(false);
        m.start_welcome();
        assert_eq!(m.phase(), MotionPhase::WelcomePulse { elapsed_ms: 0 });
    }

    #[test]
    fn pause_and_user_hidden_block_drops_and_auto_hide() {
        let mut m = PuckMotion::new(true);
        m.set_auto_hide(true);

        m.set_visibility_gates(true, true);
        assert!(!m.accepts_drops());
        assert!(!m.tick_idle(20_000));

        m.set_visibility_gates(false, false);
        assert!(!m.accepts_drops());
        assert!(!m.tick_idle(20_000));

        m.set_visibility_gates(true, false);
        assert!(m.accepts_drops());
    }
}
