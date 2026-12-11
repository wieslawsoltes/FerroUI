//! A single UI-thread read of a visual's geometry and effective layout values.
use crate::{InspectResult, Inspector, NodeId, source};
use ferroui_base::diagnostics::ValueContributorState;
use ferroui_base::layout::Layoutable;
use ferroui_base::{Rect, Ref, Visual};
use serde::{Deserialize, Serialize};
use serde_json::json;

const LAYOUT_PROPERTIES: &[&str] = &[
    "Width",
    "Height",
    "MinWidth",
    "MinHeight",
    "MaxWidth",
    "MaxHeight",
    "Margin",
    "Padding",
    "HorizontalAlignment",
    "VerticalAlignment",
    "FlowDirection",
    "ClipToBounds",
    "IsVisible",
];

/// Native, axis-aligned layout boxes in logical coordinates relative to the
/// supplied root. Visibility includes native ancestor visibility.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutSample {
    pub viewport: LayoutViewport,
    pub border: LayoutBounds,
    pub content: LayoutBounds,
    pub padding: LayoutBounds,
    pub margin: LayoutBounds,
    pub visible: bool,
    pub properties: Vec<LayoutProperty>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutViewport {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutProperty {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<LayoutPropertyOrigin>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutPropertyOrigin {
    pub kind: String,
    pub label: String,
    pub priority: String,
    pub binding: bool,
}

impl TryFrom<Rect> for LayoutBounds {
    type Error = String;

    fn try_from(rect: Rect) -> Result<Self, Self::Error> {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        if [x, y, width, height].into_iter().all(f64::is_finite) {
            Ok(Self {
                x,
                y,
                width,
                height,
            })
        } else {
            Err("The native layout contains non-finite bounds".into())
        }
    }
}

impl Inspector {
    /// Sample an already arranged visual without triggering a layout pass.
    pub fn layout_sample(visual: &Ref<Visual>, root: &Ref<Visual>) -> Result<LayoutSample, String> {
        if visual != root && !root.is_visual_ancestor_of(visual) {
            return Err("The selected visual is outside the chosen root".into());
        }
        for element in visual.get_self_and_visual_ancestors() {
            if element
                .cast::<Layoutable>()
                .is_some_and(|layout| !layout.is_measure_valid() || !layout.is_arrange_valid())
            {
                return Err(
                    "Wait for the current native layout before sampling this visual".into(),
                );
            }
            if &element == root {
                break;
            }
        }
        let viewport = LayoutBounds::try_from(root.bounds())?;
        let boxes = Self::box_model(visual, root)?;
        Ok(LayoutSample {
            viewport: LayoutViewport {
                width: viewport.width,
                height: viewport.height,
            },
            border: boxes.border.try_into()?,
            content: boxes.content.try_into()?,
            padding: boxes.padding.try_into()?,
            margin: boxes.margin.try_into()?,
            visible: visual.is_effectively_visible(),
            properties: LAYOUT_PROPERTIES
                .iter()
                .filter_map(|name| layout_property(visual, name))
                .collect(),
        })
    }

    pub(super) fn read_layout_sample(
        &mut self,
        node_id: NodeId,
        window_id: NodeId,
    ) -> InspectResult {
        let object = Self::visual_object(&self.resolve(node_id)?);
        let visual = object
            .cast::<Visual>()
            .ok_or("The selected object has no visual surface")?;
        let window = self
            .windows()
            .into_iter()
            .find(|window| window.platform_impl().is_some() && self.node_id(window) == window_id)
            .ok_or("Choose a live window from list_windows")?;
        let sample = Self::layout_sample(&visual, &window.upcast())?;
        Ok(json!({
            "node_id": node_id,
            "window_id": window_id,
            "type": object.get_type().name(),
            "source": source::location(&object),
            "sample": sample,
        }))
    }
}

fn layout_property(visual: &Visual, name: &str) -> Option<LayoutProperty> {
    let trace = Inspector::property_trace(visual, name).ok()?;
    let origin = trace
        .contributors
        .into_iter()
        .find(|entry| entry.state == ValueContributorState::Effective)
        .map(|entry| LayoutPropertyOrigin {
            kind: entry.kind_name().into(),
            priority: entry.priority_name(),
            label: entry.label,
            binding: entry.binding,
        });
    Some(LayoutProperty {
        name: trace.property,
        value: trace.effective,
        origin,
    })
}
