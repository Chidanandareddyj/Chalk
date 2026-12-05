//! Native puck + wheel overlay.
//!
//! Phase 1: layered corner puck (`window`, `paint`).
//! Drag/drop and wheel paint land in Phase 2. See SPEC.md §5 and §8.

pub mod drop_target;
pub mod fonts;
pub mod hit;
pub mod motion;
pub mod paint;
pub mod thumb;
pub mod window;
