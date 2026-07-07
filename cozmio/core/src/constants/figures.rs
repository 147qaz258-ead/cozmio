//! Unicode symbols for UI rendering.
//!
//! Adapted from Claude Code's figures.ts. Uses cross-platform
//! Unicode symbols that work on Windows, macOS, and Linux.

/// Black circle indicator (platform-aware).
pub const BLACK_CIRCLE: &str = "\u{2B24}"; // ⬤

/// Bullet operator for list items.
pub const BULLET_OPERATOR: &str = "\u{2219}"; // ∙

/// Teardrop asterisk for decoration.
pub const TEARDROP_ASTERISK: &str = "\u{273B}"; // ✻

/// Up arrow indicator.
pub const UP_ARROW: &str = "\u{2191}"; // ↑

/// Down arrow indicator (scroll hint).
pub const DOWN_ARROW: &str = "\u{2193}"; // ↓

/// Lightning bolt for fast mode indicator.
pub const LIGHTNING_BOLT: &str = "\u{21AF}"; // ↯

/// Effort level: low.
pub const EFFORT_LOW: &str = "\u{25CB}"; // ○

/// Effort level: medium.
pub const EFFORT_MEDIUM: &str = "\u{25D0}"; // ◐

/// Effort level: high.
pub const EFFORT_HIGH: &str = "\u{25CF}"; // ●

/// Effort level: max.
pub const EFFORT_MAX: &str = "\u{25C9}"; // ◉

/// Play icon for media status.
pub const PLAY_ICON: &str = "\u{25B6}"; // ▶

/// Pause icon for media status.
pub const PAUSE_ICON: &str = "\u{23F8}"; // ⏸

/// Refresh arrow for MCP resource update indicator.
pub const REFRESH_ARROW: &str = "\u{21BB}"; // ↻

/// Channel arrow for inbound channel messages.
pub const CHANNEL_ARROW: &str = "\u{2190}"; // ←

/// Injected arrow for cross-session messages.
pub const INJECTED_ARROW: &str = "\u{2192}"; // →

/// Fork glyph for fork directive indicator.
pub const FORK_GLYPH: &str = "\u{2442}"; // ⑂

/// Open diamond for running review status.
pub const DIAMOND_OPEN: &str = "\u{25C7}"; // ◇

/// Filled diamond for completed/failed review status.
pub const DIAMOND_FILLED: &str = "\u{25C6}"; // ◆

/// Reference mark (komejirushi) for away-summary recap.
pub const REFERENCE_MARK: &str = "\u{203B}"; // ※

/// Flag icon for issue flag banner.
pub const FLAG_ICON: &str = "\u{2691}"; // ⚑

/// Blockquote bar (left one-quarter block).
pub const BLOCKQUOTE_BAR: &str = "\u{258E}"; // ▎

/// Heavy horizontal box-drawing line.
pub const HEAVY_HORIZONTAL: &str = "\u{2501}"; // ━

/// Bridge spinner animation frames.
pub const BRIDGE_SPINNER_FRAMES: &[&str] = &[
    "\u{00B7}|\u{00B7}",
    "\u{00B7}/\u{00B7}",
    "\u{00B7}\u{2014}\u{00B7}",
    "\u{00B7}\\\u{00B7}",
];

/// Bridge ready indicator.
pub const BRIDGE_READY_INDICATOR: &str = "\u{00B7}\u{2714}\u{FE0E}\u{00B7}";

/// Bridge failed indicator.
pub const BRIDGE_FAILED_INDICATOR: &str = "\u{00D7}";
