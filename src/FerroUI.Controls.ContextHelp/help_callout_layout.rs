//! Where a help callout goes around the control it explains: a readable card inside the
//! viewport, a spotlight on the visible part of the control and the dimmed rest. Pure geometry in
//! the coordinates the host gives (device-independent units of one visual); it never reads a
//! document or runs a command.

use ferroui_base::{Rect, Size};
use serde::{Deserialize, Serialize};

/// What the placement reads of a rectangle beyond [`Rect`] itself.
trait RectExt {
    fn is_valid(self) -> bool;
    fn encloses(self, other: Rect) -> bool;
    fn intersection(self, other: Rect) -> Option<Rect>;
    fn inset(self, amount: f64) -> Rect;
    fn grown(self, amount: f64) -> Rect;
    fn area(self) -> f64;
}

impl RectExt for Rect {
    fn is_valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.0
            && self.height > 0.0
            && self.right().is_finite()
            && self.bottom().is_finite()
    }

    fn encloses(self, other: Rect) -> bool {
        other.x >= self.x && other.y >= self.y && other.right() <= self.right() && other.bottom() <= self.bottom()
    }

    fn intersection(self, other: Rect) -> Option<Rect> {
        if !self.is_valid() || !other.is_valid() {
            return None;
        }
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
    }

    fn inset(self, amount: f64) -> Rect {
        let x = amount.min(self.width / 2.0);
        let y = amount.min(self.height / 2.0);
        Rect::new(self.x + x, self.y + y, (self.width - x * 2.0).max(0.0), (self.height - y * 2.0).max(0.0))
    }

    fn grown(self, amount: f64) -> Rect {
        Rect::new(self.x - amount, self.y - amount, self.width + amount * 2.0, self.height + amount * 2.0)
    }

    fn area(self) -> f64 {
        self.width * self.height
    }
}

/// Where a help card goes around its target (the names of `TeachingTipPlacementMode`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum HelpPlacementMode {
    /// Below the target, else beside it, else above it: the first side a full card fits on.
    #[default]
    Auto = 0,
    /// Above the target.
    Top = 1,
    /// Below the target.
    Bottom = 2,
    /// Left of the target.
    Left = 3,
    /// Right of the target.
    Right = 4,
    /// Centered in the viewport, with no side relation to the target.
    Center = 5,
}

/// How much of the target of a help card is visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum HelpAnchorVisibility {
    /// Entirely inside the viewport.
    Visible = 0,
    /// Partly inside the viewport; the spotlight covers the visible part.
    PartiallyVisible = 1,
    /// Outside the viewport (scrolled away or clipped).
    Offscreen = 2,
    /// No target: unmounted or not given.
    #[default]
    Missing = 3,
}

/// The options of a callout layout ([`HelpCalloutLayout::compute`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HelpCalloutOptions {
    /// The preferred side.
    pub preferred: HelpPlacementMode,
    /// The distance kept from the edges of the viewport.
    pub margin: f64,
    /// The distance between the spotlight and the card.
    pub gap: f64,
    /// How far the spotlight extends around the visible target.
    pub spotlight_padding: f64,
    /// The smallest readable card width, below which a side is not used.
    pub min_card_width: f64,
    /// The smallest readable card height, below which a side is not used.
    pub min_card_height: f64,
}

impl Default for HelpCalloutOptions {
    fn default() -> Self {
        Self {
            preferred: HelpPlacementMode::Auto,
            margin: 8.0,
            gap: 12.0,
            spotlight_padding: 4.0,
            min_card_width: 240.0,
            min_card_height: 220.0,
        }
    }
}

/// The layout of a help callout in its viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpCalloutLayout {
    /// The card: inside the viewport, at least the readable minimum where the viewport allows.
    pub callout: Rect,
    /// The spotlight: the visible part of the target with its padding; `None` without a visible
    /// target.
    pub spotlight: Option<Rect>,
    /// Disjoint rectangles: no compounded dimming where the strips meet.
    pub dimming: Vec<Rect>,
    /// The side the card was placed on.
    pub placement: HelpPlacementMode,
    /// How much of the target is visible.
    pub anchor_visibility: HelpAnchorVisibility,
    /// True only when the viewport cannot accommodate the readable card beside
    /// its anchor. Hosts can then keep an explicit "Show tool" affordance.
    pub overlaps_target: bool,
    /// Whether the card is smaller than a full card (340 by 360), for a denser presentation.
    pub compact: bool,
}

fn positive(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1_000_000_000.0)
    } else {
        fallback
    }
}

fn safe_viewport(rect: Rect) -> Rect {
    let coordinate = |value: f64| {
        if value.is_finite() {
            value.clamp(-1_000_000_000.0, 1_000_000_000.0)
        } else {
            0.0
        }
    };
    Rect::new(
        coordinate(rect.x),
        coordinate(rect.y),
        positive(rect.width, 0.0),
        positive(rect.height, 0.0),
    )
}

fn clamp_card(x: f64, y: f64, size: Size, area: Rect) -> Rect {
    let width = size.width.min(area.width).max(0.0);
    let height = size.height.min(area.height).max(0.0);
    Rect::new(
        x.clamp(area.x, (area.right() - width).max(area.x)),
        y.clamp(area.y, (area.bottom() - height).max(area.y)),
        width,
        height,
    )
}

impl HelpCalloutLayout {
/// Computes a readable, bounded card and a clipped spotlight. Geometry is
/// independent of FerroUI and never reads a document or invokes a command.
///
/// The host should clip `target` against its scroll containers first. Missing or
/// entirely offscreen targets produce a centered help card with no false highlight.
/// When no side fits a readable card, a bounded fallback minimizes target overlap.
/// Non-finite/negative layout input is sanitized, so resize/teardown cannot emit
/// invalid native layout coordinates.
pub fn compute(
    viewport: Rect,
    target: Option<Rect>,
    preferred_size: Size,
    options: HelpCalloutOptions,
) -> Self {
    let viewport = safe_viewport(viewport);
    // Keep an interior even at very small sizes; the card can scroll vertically.
    let margin = positive(options.margin, 8.0)
        .min(viewport.width / 4.0)
        .min(viewport.height / 4.0);
    let safe = viewport.inset(margin);
    let gap = positive(options.gap, 12.0);
    let padding = positive(options.spotlight_padding, 4.0);
    let size = Size::new(
        positive(preferred_size.width, 360.0).min(safe.width),
        positive(preferred_size.height, 420.0).min(safe.height),
    );
    let min_size = Size::new(
        positive(options.min_card_width, 240.0).min(size.width),
        positive(options.min_card_height, 220.0).min(size.height),
    );
    let target = target.filter(|rect| rect.is_valid());
    let clipped = target.and_then(|rect| rect.intersection(viewport));
    let anchor_visibility = match (target, clipped) {
        (None, _) => HelpAnchorVisibility::Missing,
        (Some(_), None) => HelpAnchorVisibility::Offscreen,
        (Some(target), Some(_)) if viewport.encloses(target) => HelpAnchorVisibility::Visible,
        _ => HelpAnchorVisibility::PartiallyVisible,
    };
    let spotlight = clipped.and_then(|rect| rect.grown(padding).intersection(viewport));
    let centered = || {
        clamp_card(
            safe.x + (safe.width - size.width) / 2.0,
            safe.y + (safe.height - size.height) / 2.0,
            size,
            safe,
        )
    };
    let (callout, placement) = if let Some(anchor) =
        spotlight.filter(|_| options.preferred != HelpPlacementMode::Center)
    {
        let order = match options.preferred {
            HelpPlacementMode::Top => [
                HelpPlacementMode::Top,
                HelpPlacementMode::Bottom,
                HelpPlacementMode::Right,
                HelpPlacementMode::Left,
            ],
            HelpPlacementMode::Left => [
                HelpPlacementMode::Left,
                HelpPlacementMode::Right,
                HelpPlacementMode::Bottom,
                HelpPlacementMode::Top,
            ],
            HelpPlacementMode::Right => [
                HelpPlacementMode::Right,
                HelpPlacementMode::Left,
                HelpPlacementMode::Bottom,
                HelpPlacementMode::Top,
            ],
            _ => [
                HelpPlacementMode::Bottom,
                HelpPlacementMode::Right,
                HelpPlacementMode::Left,
                HelpPlacementMode::Top,
            ],
        };
        let side = |placement| {
            let area = match placement {
                HelpPlacementMode::Top => Rect::new(
                    safe.x,
                    safe.y,
                    safe.width,
                    (anchor.y - gap - safe.y).max(0.0).min(safe.height),
                ),
                HelpPlacementMode::Bottom => {
                    let y = (anchor.bottom() + gap).max(safe.y).min(safe.bottom());
                    Rect::new(safe.x, y, safe.width, safe.bottom() - y)
                }
                HelpPlacementMode::Left => Rect::new(
                    safe.x,
                    safe.y,
                    (anchor.x - gap - safe.x).max(0.0).min(safe.width),
                    safe.height,
                ),
                HelpPlacementMode::Right => {
                    let x = (anchor.right() + gap).max(safe.x).min(safe.right());
                    Rect::new(x, safe.y, safe.right() - x, safe.height)
                }
                _ => safe,
            };
            let candidate_size =
                Size::new(size.width.min(area.width), size.height.min(area.height));
            let x = match placement {
                HelpPlacementMode::Left => area.right() - candidate_size.width,
                HelpPlacementMode::Right => area.x,
                _ => anchor.x + (anchor.width - candidate_size.width) / 2.0,
            };
            let y = match placement {
                HelpPlacementMode::Top => area.bottom() - candidate_size.height,
                HelpPlacementMode::Bottom => area.y,
                _ => anchor.y + (anchor.height - candidate_size.height) / 2.0,
            };
            (clamp_card(x, y, candidate_size, area), placement)
        };
        let candidates = order.map(side);
        if let Some(candidate) = candidates
            .iter()
            .find(|(rect, _)| rect.width >= size.width && rect.height >= size.height)
        {
            *candidate
        } else if let Some(candidate) = candidates
            .iter()
            .filter(|(rect, _)| rect.width >= min_size.width && rect.height >= min_size.height)
            .max_by(|(left, _), (right, _)| left.area().total_cmp(&right.area()))
        {
            *candidate
        } else {
            let candidates = [
                clamp_card(
                    safe.right() - size.width,
                    safe.bottom() - size.height,
                    size,
                    safe,
                ),
                clamp_card(safe.x, safe.bottom() - size.height, size, safe),
                clamp_card(safe.right() - size.width, safe.y, size, safe),
                clamp_card(safe.x, safe.y, size, safe),
                centered(),
            ];
            let rect = candidates
                .into_iter()
                .min_by(|left, right| {
                    let overlap = |rect: Rect| rect.intersection(anchor).map_or(0.0, RectExt::area);
                    overlap(*left).total_cmp(&overlap(*right))
                })
                .unwrap_or_else(centered);
            (rect, HelpPlacementMode::Center)
        }
    } else {
        (centered(), HelpPlacementMode::Center)
    };
    Self {
        callout,
        spotlight,
        dimming: Self::dimming_regions(viewport, spotlight),
        placement,
        anchor_visibility,
        overlaps_target: spotlight.is_some_and(|target| target.intersection(callout).is_some()),
        compact: callout.width < 340.0 || callout.height < 360.0,
    }
}

/// Splits the dim surface into at most four non-overlapping rectangles around
/// the clipped spotlight. With no visible hole, one rectangle covers the viewport.
pub fn dimming_regions(viewport: Rect, hole: Option<Rect>) -> Vec<Rect> {
    let viewport = safe_viewport(viewport);
    if !viewport.is_valid() {
        return Vec::new();
    }
    let Some(hole) = hole.and_then(|hole| hole.intersection(viewport)) else {
        return vec![viewport];
    };
    [
        Rect::new(viewport.x, viewport.y, viewport.width, hole.y - viewport.y),
        Rect::new(
            viewport.x,
            hole.bottom(),
            viewport.width,
            viewport.bottom() - hole.bottom(),
        ),
        Rect::new(viewport.x, hole.y, hole.x - viewport.x, hole.height),
        Rect::new(
            hole.right(),
            hole.y,
            viewport.right() - hole.right(),
            hole.height,
        ),
    ]
    .into_iter()
    .filter(|rect| rect.is_valid())
    .collect()
}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(view: Rect, target: Option<Rect>) -> HelpCalloutLayout {
        HelpCalloutLayout::compute(view, target, Size::new(360.0, 420.0), HelpCalloutOptions::default())
    }

    #[test]
    fn desktop_card_prefers_a_full_size_side_without_covering_its_tool() {
        let layout = place(
            Rect::new(0.0, 0.0, 1280.0, 800.0),
            Some(Rect::new(200.0, 20.0, 100.0, 44.0)),
        );
        assert_eq!(layout.placement, HelpPlacementMode::Bottom);
        assert_eq!(layout.callout.width, 360.0);
        assert_eq!(layout.callout.height, 420.0);
        assert!(!layout.overlaps_target);
    }

    #[test]
    fn cards_remain_readable_and_bounded_in_phone_and_landscape_viewports() {
        for (width, height) in [
            (320.0, 568.0),
            (568.0, 320.0),
            (844.0, 390.0),
            (1920.0, 1080.0),
        ] {
            let viewport = Rect::new(12.0, 24.0, width, height);
            for x in [
                viewport.x,
                viewport.x + width / 2.0,
                viewport.right() - 44.0,
            ] {
                for y in [
                    viewport.y,
                    viewport.y + height / 2.0,
                    viewport.bottom() - 44.0,
                ] {
                    let layout = place(viewport, Some(Rect::new(x, y, 44.0, 44.0)));
                    assert!(viewport.encloses(layout.callout), "{layout:?}");
                    assert!(layout.callout.width >= 240.0, "{layout:?}");
                    assert!(layout.callout.height >= 220.0, "{layout:?}");
                    assert!(layout.callout.is_valid());
                }
            }
        }
    }

    #[test]
    fn hidden_or_missing_anchors_do_not_create_a_false_spotlight() {
        let viewport = Rect::new(0.0, 0.0, 320.0, 568.0);
        let missing = place(viewport, None);
        assert_eq!(missing.anchor_visibility, HelpAnchorVisibility::Missing);
        assert_eq!(missing.spotlight, None);
        assert_eq!(missing.dimming, vec![viewport]);
        let offscreen = place(viewport, Some(Rect::new(400.0, 700.0, 44.0, 44.0)));
        assert_eq!(offscreen.anchor_visibility, HelpAnchorVisibility::Offscreen);
        assert_eq!(offscreen.spotlight, None);
        assert_eq!(offscreen.placement, HelpPlacementMode::Center);
        assert_eq!(missing.callout, offscreen.callout);
    }

    #[test]
    fn partially_clipped_anchor_is_clipped_before_adding_spotlight_padding() {
        let viewport = Rect::new(0.0, 0.0, 320.0, 568.0);
        let layout = place(viewport, Some(Rect::new(-30.0, 10.0, 70.0, 44.0)));
        assert_eq!(layout.anchor_visibility, HelpAnchorVisibility::PartiallyVisible);
        assert_eq!(layout.spotlight, Some(Rect::new(0.0, 6.0, 44.0, 52.0)));
    }

    #[test]
    fn full_viewport_anchor_uses_an_explicit_bounded_overlap_fallback() {
        let viewport = Rect::new(0.0, 0.0, 320.0, 568.0);
        let layout = place(viewport, Some(viewport));
        assert_eq!(layout.placement, HelpPlacementMode::Center);
        assert!(layout.overlaps_target);
        assert!(viewport.encloses(layout.callout));
        assert!(layout.dimming.is_empty());
    }

    #[test]
    fn dimming_rectangles_cover_exactly_the_complement_without_double_dimming() {
        let viewport = Rect::new(20.0, 30.0, 320.0, 568.0);
        for hole in [
            Rect::new(10.0, 10.0, 100.0, 100.0),
            Rect::new(80.0, 140.0, 60.0, 44.0),
            viewport,
        ] {
            let clipped = viewport.intersection(hole).unwrap();
            let regions = HelpCalloutLayout::dimming_regions(viewport, Some(hole));
            assert!(
                (regions.iter().copied().map(RectExt::area).sum::<f64>() + clipped.area()
                    - viewport.area())
                .abs()
                    < 0.001
            );
            for (index, rect) in regions.iter().enumerate() {
                assert!(viewport.encloses(*rect));
                assert!(rect.intersection(clipped).is_none());
                for other in regions.iter().skip(index + 1) {
                    assert!(rect.intersection(*other).is_none());
                }
            }
        }
    }

    #[test]
    fn invalid_and_tiny_input_never_emits_nan_infinity_or_negative_sizes() {
        for viewport in [
            Rect::new(0.0, 0.0, 0.0, 0.0),
            Rect::new(f64::NAN, f64::INFINITY, -1.0, 10.0),
            Rect::new(0.0, 0.0, 1.0, 1.0),
            Rect::new(f64::MAX, 0.0, f64::MAX, 1.0),
        ] {
            let layout = HelpCalloutLayout::compute(
                viewport,
                Some(Rect::new(f64::NAN, 1.0, 44.0, 44.0)),
                Size::new(f64::NAN, f64::INFINITY),
                HelpCalloutOptions {
                    margin: f64::NAN,
                    gap: -1.0,
                    ..Default::default()
                },
            );
            assert!(layout.callout.x.is_finite() && layout.callout.y.is_finite());
            assert!(layout.callout.width.is_finite() && layout.callout.width >= 0.0);
            assert!(layout.callout.height.is_finite() && layout.callout.height >= 0.0);
            assert!(safe_viewport(viewport).encloses(layout.callout));
            assert_eq!(layout.anchor_visibility, HelpAnchorVisibility::Missing);
        }
    }

    #[test]
    fn preferred_side_is_used_when_it_fits() {
        let layout = HelpCalloutLayout::compute(
            Rect::new(0.0, 0.0, 1400.0, 1000.0),
            Some(Rect::new(650.0, 450.0, 44.0, 44.0)),
            Size::new(320.0, 300.0),
            HelpCalloutOptions {
                preferred: HelpPlacementMode::Left,
                ..Default::default()
            },
        );
        assert_eq!(layout.placement, HelpPlacementMode::Left);
        assert!(!layout.overlaps_target);
    }
}
