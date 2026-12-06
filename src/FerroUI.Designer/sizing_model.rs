use crate::sizing_context::{AxisBehavior, SizeAxis};
use ferroui_designer_core::NodeId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SizingMode {
    Fixed,
    FitContent,
    Fill,
    Automatic,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SizingLimit {
    Min,
    Max,
}

pub(crate) enum SizingEdit {
    SetMode {
        mode: SizingMode,
        value: Option<f64>,
    },
    SetLimit {
        limit: SizingLimit,
        value: Option<f64>,
    },
}

#[derive(Serialize)]
pub(crate) struct SizingModel {
    pub(crate) node: NodeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) owner: Option<SizingOwner>,
    pub(crate) axes: [SizingAxisModel; 2],
}

#[derive(Serialize)]
pub(crate) struct SizingOwner {
    pub(crate) node: NodeId,
    #[serde(rename = "type")]
    pub(crate) control_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct SizingAxisModel {
    pub(crate) axis: SizeAxis,
    pub(crate) mode: SizingMode,
    pub(crate) behavior: AxisBehavior,
    #[serde(rename = "behaviorDescription")]
    pub(crate) behavior_description: &'static str,
    pub(crate) authored: AuthoredSize,
    pub(crate) effective: EffectiveSize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) actual: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) desired: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) slot: Option<f64>,
    pub(crate) supports: SizingSupport,
}

#[derive(Serialize)]
pub(crate) struct AuthoredSize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) alignment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct EffectiveSize {
    pub(crate) size: Option<f64>,
    pub(crate) alignment: String,
    pub(crate) min: f64,
    pub(crate) max: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct SizingSupport {
    pub(crate) fixed: Support,
    pub(crate) fit_content: Support,
    pub(crate) fill: Support,
    pub(crate) min: Support,
    pub(crate) max: Support,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Support {
    pub(crate) enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) disabled_reason: Option<String>,
}

impl Support {
    pub(super) fn new(result: Result<(), String>) -> Self {
        Self {
            enabled: result.is_ok(),
            disabled_reason: result.err(),
        }
    }
}
