use crate::LayoutMatch;
use ferroui_designer_tools::{Alignment, Axis};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArrangementOperation {
    #[default]
    Gap,
    AlignLeft,
    AlignHorizontalCenter,
    AlignRight,
    AlignTop,
    AlignVerticalCenter,
    AlignBottom,
    DistributeHorizontal,
    DistributeVertical,
    MatchWidth,
    MatchHeight,
    MatchSize,
}

impl ArrangementOperation {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Gap => "Arrange equal gaps",
            Self::AlignLeft => "Align left",
            Self::AlignHorizontalCenter => "Center horizontally",
            Self::AlignRight => "Align right",
            Self::AlignTop => "Align top",
            Self::AlignVerticalCenter => "Center vertically",
            Self::AlignBottom => "Align bottom",
            Self::DistributeHorizontal => "Distribute horizontally",
            Self::DistributeVertical => "Distribute vertically",
            Self::MatchWidth => LayoutMatch::Width.label(),
            Self::MatchHeight => LayoutMatch::Height.label(),
            Self::MatchSize => LayoutMatch::Size.label(),
        }
    }

    pub(super) fn alignment(self) -> Option<(Axis, Alignment)> {
        Some(match self {
            Self::AlignLeft => (Axis::Horizontal, Alignment::Left),
            Self::AlignHorizontalCenter => (Axis::Horizontal, Alignment::HorizontalCenter),
            Self::AlignRight => (Axis::Horizontal, Alignment::Right),
            Self::AlignTop => (Axis::Vertical, Alignment::Top),
            Self::AlignVerticalCenter => (Axis::Vertical, Alignment::VerticalCenter),
            Self::AlignBottom => (Axis::Vertical, Alignment::Bottom),
            _ => return None,
        })
    }

    pub(super) fn distribution(self) -> Option<Axis> {
        match self {
            Self::DistributeHorizontal => Some(Axis::Horizontal),
            Self::DistributeVertical => Some(Axis::Vertical),
            _ => None,
        }
    }

    pub(super) fn size_match(self) -> Option<LayoutMatch> {
        match self {
            Self::MatchWidth => Some(LayoutMatch::Width),
            Self::MatchHeight => Some(LayoutMatch::Height),
            Self::MatchSize => Some(LayoutMatch::Size),
            _ => None,
        }
    }
}
