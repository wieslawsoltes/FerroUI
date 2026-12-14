//! Translate the native flow axis, gaps and reverse order between panel families.
use ferroui_base::layout::Orientation;
use ferroui_controls::{
    FlexDirection, FlexPanel, FlexWrap, ReversibleStackPanel, StackPanel, WrapPanel,
};
use std::collections::BTreeMap;

pub(crate) const PANEL_TYPES: [&str; 4] = [
    "StackPanel",
    "ReversibleStackPanel",
    "WrapPanel",
    "FlexPanel",
];

pub(super) struct Recipe {
    orientation: Orientation,
    reversed: bool,
    primary_gap: f64,
    line_gap: f64,
    wrapping: FlexWrap,
    pub(super) fields: BTreeMap<&'static str, String>,
}

impl Recipe {
    pub(super) fn read(visual: &ferroui_base::Visual, kind: &str) -> Result<Self, String> {
        let recipe = match kind {
            "StackPanel" | "ReversibleStackPanel" => {
                let panel = visual
                    .downcast_ref::<StackPanel>()
                    .ok_or("The native stack changed")?;
                let orientation = panel.orientation();
                let reversed = visual
                    .downcast_ref::<ReversibleStackPanel>()
                    .is_some_and(|panel| panel.reverse_order());
                let mut fields = BTreeMap::from([
                    ("Orientation", format!("{orientation:?}")),
                    ("Spacing", number(panel.spacing())),
                    (
                        "AreHorizontalSnapPointsRegular",
                        toggle(panel.are_horizontal_snap_points_regular()),
                    ),
                    (
                        "AreVerticalSnapPointsRegular",
                        toggle(panel.are_vertical_snap_points_regular()),
                    ),
                ]);
                if kind == "ReversibleStackPanel" {
                    fields.insert("ReverseOrder", toggle(reversed));
                }
                Self {
                    orientation,
                    reversed,
                    primary_gap: panel.spacing(),
                    line_gap: 0.0,
                    wrapping: FlexWrap::NoWrap,
                    fields,
                }
            }
            "WrapPanel" => {
                let panel = visual
                    .downcast_ref::<WrapPanel>()
                    .ok_or("The native wrap panel changed")?;
                let orientation = panel.orientation();
                Self {
                    orientation,
                    reversed: false,
                    primary_gap: panel.item_spacing(),
                    line_gap: panel.line_spacing(),
                    wrapping: FlexWrap::Wrap,
                    fields: BTreeMap::from([
                        ("Orientation", format!("{orientation:?}")),
                        ("ItemSpacing", number(panel.item_spacing())),
                        ("LineSpacing", number(panel.line_spacing())),
                        ("ItemWidth", dimension(panel.item_width())),
                        ("ItemHeight", dimension(panel.item_height())),
                        ("ItemsAlignment", format!("{:?}", panel.items_alignment())),
                        ("ItemsStretch", format!("{:?}", panel.items_stretch())),
                    ]),
                }
            }
            "FlexPanel" => {
                let panel = visual
                    .downcast_ref::<FlexPanel>()
                    .ok_or("The native flex panel changed")?;
                let direction = panel.direction();
                let (orientation, reversed) = match direction {
                    FlexDirection::Row => (Orientation::Horizontal, false),
                    FlexDirection::RowReverse => (Orientation::Horizontal, true),
                    FlexDirection::Column => (Orientation::Vertical, false),
                    FlexDirection::ColumnReverse => (Orientation::Vertical, true),
                };
                let (primary_gap, line_gap) = match orientation {
                    Orientation::Horizontal => (panel.column_spacing(), panel.row_spacing()),
                    Orientation::Vertical => (panel.row_spacing(), panel.column_spacing()),
                };
                Self {
                    orientation,
                    reversed,
                    primary_gap,
                    line_gap,
                    wrapping: panel.wrap(),
                    fields: BTreeMap::from([
                        ("Direction", format!("{direction:?}")),
                        ("Wrap", format!("{:?}", panel.wrap())),
                        ("RowSpacing", number(panel.row_spacing())),
                        ("ColumnSpacing", number(panel.column_spacing())),
                        ("JustifyContent", format!("{:?}", panel.justify_content())),
                        ("AlignItems", format!("{:?}", panel.align_items())),
                        ("AlignContent", format!("{:?}", panel.align_content())),
                    ]),
                }
            }
            _ => return Err("Select a supported native flow panel".into()),
        };
        Ok(recipe)
    }

    pub(super) fn values_for(&self, target: &str) -> Result<Vec<(&'static str, String)>, String> {
        if !self.primary_gap.is_finite() || !self.line_gap.is_finite() {
            return Err("The current panel gaps must be finite before conversion".into());
        }
        if self.reversed && matches!(target, "StackPanel" | "WrapPanel") {
            return Err(
                "Choose a destination that supports reverse order or turn off reverse order first"
                    .into(),
            );
        }
        if self.wrapping == FlexWrap::WrapReverse {
            return Err("Turn off reverse wrapping before converting the FlexPanel".into());
        }
        if matches!(target, "WrapPanel" | "FlexPanel")
            && (self.primary_gap < 0.0 || self.line_gap < 0.0)
        {
            return Err("Use nonnegative gaps before converting to the selected panel type".into());
        }
        let axis = || ("Orientation", format!("{:?}", self.orientation));
        match target {
            "StackPanel" => Ok(vec![axis(), ("Spacing", number(self.primary_gap))]),
            "ReversibleStackPanel" => Ok(vec![
                axis(),
                ("Spacing", number(self.primary_gap)),
                ("ReverseOrder", toggle(self.reversed)),
            ]),
            "WrapPanel" => Ok(vec![
                axis(),
                ("ItemSpacing", number(self.primary_gap)),
                ("LineSpacing", number(self.line_gap)),
            ]),
            "FlexPanel" => {
                let (direction, row, column) = match (self.orientation, self.reversed) {
                    (Orientation::Horizontal, false) => {
                        (FlexDirection::Row, self.line_gap, self.primary_gap)
                    }
                    (Orientation::Horizontal, true) => {
                        (FlexDirection::RowReverse, self.line_gap, self.primary_gap)
                    }
                    (Orientation::Vertical, false) => {
                        (FlexDirection::Column, self.primary_gap, self.line_gap)
                    }
                    (Orientation::Vertical, true) => (
                        FlexDirection::ColumnReverse,
                        self.primary_gap,
                        self.line_gap,
                    ),
                };
                Ok(vec![
                    ("Direction", format!("{direction:?}")),
                    ("Wrap", format!("{:?}", self.wrapping)),
                    ("RowSpacing", number(row)),
                    ("ColumnSpacing", number(column)),
                ])
            }
            _ => Err("Choose a supported destination panel type".into()),
        }
    }
}

fn number(value: f64) -> String {
    if value == 0.0 {
        "0".into()
    } else {
        value.to_string()
    }
}

fn dimension(value: f64) -> String {
    if value.is_nan() {
        "Auto".into()
    } else {
        number(value)
    }
}

fn toggle(value: bool) -> String {
    if value {
        "True".into()
    } else {
        "False".into()
    }
}
