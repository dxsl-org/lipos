// SPDX-License-Identifier: MIT OR Apache-2.0
//! Screen insets (safe areas and virtual keyboard occlusion) in logical pixels.

use core::ops::BitOr;

/// Non-negative insets along the four edges of a window, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeInsets {
    /// Inset from the top edge (status bar, notch, Dynamic Island).
    pub top: f32,
    /// Inset from the right edge (landscape notch / rounded corners).
    pub right: f32,
    /// Inset from the bottom edge (home indicator, navigation bar, keyboard).
    pub bottom: f32,
    /// Inset from the left edge (landscape notch / rounded corners).
    pub left: f32,
}

impl EdgeInsets {
    /// Zero inset on every side.
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// Insets for each edge (top, right, bottom, left).
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Equal inset `v` on all four edges.
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// Equal `vertical` (top/bottom) and `horizontal` (left/right) insets.
    pub const fn symmetric(vertical: f32, horizontal: f32) -> Self {
        Self::new(vertical, horizontal, vertical, horizontal)
    }

    /// Total horizontal inset (`left + right`).
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    /// Total vertical inset (`top + bottom`).
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }

    /// Clamp non-finite or negative components to `0.0`.
    pub fn sanitized(self) -> Self {
        let clean = |v: f32| if v.is_finite() && v > 0.0 { v } else { 0.0 };
        Self {
            top: clean(self.top),
            right: clean(self.right),
            bottom: clean(self.bottom),
            left: clean(self.left),
        }
    }
}

/// Which edges a [`SafeArea`](crate::widgets::SafeArea) pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafeEdges(u8);

impl SafeEdges {
    /// Pad no edges.
    pub const NONE: Self = Self(0);
    /// Pad the top edge.
    pub const TOP: Self = Self(1 << 0);
    /// Pad the right edge.
    pub const RIGHT: Self = Self(1 << 1);
    /// Pad the bottom edge.
    pub const BOTTOM: Self = Self(1 << 2);
    /// Pad the left edge.
    pub const LEFT: Self = Self(1 << 3);
    /// Pad left and right edges.
    pub const HORIZONTAL: Self = Self(Self::LEFT.0 | Self::RIGHT.0);
    /// Pad top and bottom edges.
    pub const VERTICAL: Self = Self(Self::TOP.0 | Self::BOTTOM.0);
    /// Pad all four edges.
    pub const ALL: Self = Self(Self::TOP.0 | Self::RIGHT.0 | Self::BOTTOM.0 | Self::LEFT.0);

    /// True when every edge in `other` is enabled.
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Combine two edge sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl Default for SafeEdges {
    fn default() -> Self {
        Self::ALL
    }
}

impl BitOr for SafeEdges {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_negative_and_non_finite() {
        let raw = EdgeInsets::new(-5.0, f32::NAN, 24.0, f32::INFINITY);
        assert_eq!(raw.sanitized(), EdgeInsets::new(0.0, 0.0, 24.0, 0.0));
    }

    #[test]
    fn safe_edges_bit_ops() {
        let edges = SafeEdges::TOP | SafeEdges::BOTTOM;
        assert_eq!(edges, SafeEdges::VERTICAL);
        assert!(SafeEdges::ALL.contains(edges));
        assert!(!edges.contains(SafeEdges::LEFT));
    }
}
