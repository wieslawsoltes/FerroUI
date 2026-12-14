//! Review and apply measured arrangement changes to authored siblings.
use crate::DesignerSession;
use crate::layout_property::{LayoutTarget, RustLayoutMap, RustSource};
use crate::layout_source::plan_rust_layout_edit;
use crate::workspace_tools::{measured_artboard_bounds, parent};
use ferroui_controls::{Canvas, Panel, ReversibleStackPanel, StackPanel};
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_rsx::RsxChildEdit;
use ferroui_designer_tools::{Axis, Rect};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

#[path = "arrangement_geometry.rs"]
mod geometry;
#[path = "arrangement_source.rs"]
mod source;

#[path = "arrangement_operation.rs"]
mod operation;
#[path = "arrangement_rounding.rs"]
mod rounding;
#[path = "arrangement_match.rs"]
mod size_match;
#[path = "arrangement_stack.rs"]
mod stack;

pub(crate) use operation::ArrangementOperation;
pub(crate) use rounding::slot_for_exact_translation;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArrangementAxis {
    Horizontal,
    Vertical,
    Both,
}

impl From<Axis> for ArrangementAxis {
    fn from(axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self::Horizontal,
            Axis::Vertical => Self::Vertical,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArrangementLayout {
    Canvas,
    Stack,
}

impl ArrangementLayout {
    fn is_canvas(&self) -> bool {
        *self == Self::Canvas
    }
}

#[derive(Serialize)]
pub(crate) struct ArrangementPlan {
    pub(crate) model: String,
    pub(crate) edit_count: usize,
    pub(crate) parent: NodeId,
    #[serde(skip_serializing_if = "ArrangementLayout::is_canvas")]
    pub(crate) layout: ArrangementLayout,
    pub(crate) operation: ArrangementOperation,
    pub(crate) axis: ArrangementAxis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) gaps: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) spacing: Option<f64>,
    pub(crate) items: Vec<ArrangementItem>,
}

#[derive(Serialize)]
pub(crate) struct ArrangementItem {
    pub(crate) node: NodeId,
    #[serde(rename = "type")]
    pub(crate) control_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    pub(crate) before: Rect,
    pub(crate) after: Rect,
}

pub(crate) struct CheckedArrangement {
    pub(crate) report: ArrangementPlan,
    pub(crate) edits: Vec<Edit>,
    pub(crate) rust: Option<(RsxChildEdit, ferroui_designer_core::Document)>,
}

impl CheckedArrangement {
    pub(crate) fn require_model(&self, expected: &str) -> Result<(), String> {
        if self.report.model == expected {
            Ok(())
        } else {
            Err("The accepted arrangement changed; read the current plan before applying it".into())
        }
    }
}

impl DesignerSession {
    pub(crate) fn arrangement_context(&self) -> Result<(NodeId, ArrangementLayout), String> {
        let selection = self.arrangement_targets(self.selection(), None)?;
        Ok((selection.owner, selection.layout))
    }

    pub(crate) fn arrangement_model(
        &self,
        operation: ArrangementOperation,
        gap: Option<f64>,
    ) -> Result<ArrangementPlan, String> {
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        Ok(self
            .plan_arrangement(
                self.selection(),
                operation,
                gap,
                projection
                    .as_ref()
                    .map(|projection| (self.authored_source(), projection)),
            )?
            .report)
    }

    pub(crate) fn apply_arrangement(
        &mut self,
        operation: ArrangementOperation,
        gap: Option<f64>,
        expected_model: &str,
    ) -> Result<(), String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        let checked = self.plan_arrangement(
            self.selection(),
            operation,
            gap,
            projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection)),
        )?;
        checked.require_model(expected_model)?;
        if let Some((plan, draft)) = checked.rust {
            let change = self
                .commit_rust_child_edit(operation.label(), plan, &draft)
                .map_err(|error| error.to_string())?;
            if !change.is_empty() {
                self.changed(true);
            }
        } else if !checked.edits.is_empty() {
            self.apply(operation.label(), checked.edits)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn plan_arrangement(
        &self,
        selection: &[NodeId],
        operation: ArrangementOperation,
        gap: Option<f64>,
        rust: Option<RustSource<'_>>,
    ) -> Result<CheckedArrangement, String> {
        if operation != ArrangementOperation::Gap && gap.is_some() {
            return Err("An exact gap is only accepted for Arrange equal gaps".into());
        }
        let map = rust.map(RustLayoutMap::new);
        let context = self.arrangement_targets(selection, map.as_ref())?;
        let owner = context.owner;
        let targets = &context.targets;
        if context.layout == ArrangementLayout::Stack && operation != ArrangementOperation::Gap {
            return Err("Stack groups support Equal Gaps. Use Canvas siblings for the other arrangement operations.".into());
        }
        let bounds = measured_artboard_bounds(self, selection)?;
        for (_, rect) in &bounds {
            rect.validate().map_err(|error| error.to_string())?;
            if rect.width <= 0.0 || rect.height <= 0.0 {
                return Err(
                    "Smart Arrangement needs measured controls with positive bounds".into(),
                );
            }
        }
        let (draft, edits, spacing) = if let Some(order) = &context.stack_order {
            let owner = LayoutTarget::find(self, owner, map.as_ref())?
                .ok_or("The StackPanel has no accepted authored layout mapping")?;
            let (draft, edits, spacing) = stack::plan(&owner, targets, &bounds, order, gap)?;
            (draft, edits, Some(spacing))
        } else if let Some(mode) = operation.size_match() {
            let (draft, edits) = size_match::plan(self, owner, selection, targets, &bounds, mode)?;
            (draft, edits, None)
        } else {
            let draft = geometry::draft(&bounds, operation, gap)?;
            let edits = source::source_plan(self, owner, targets, &draft)?;
            (draft, edits, None)
        };
        let prepared_rust = if let Some((_, projection)) = rust {
            plan_rust_layout_edit(
                self.document(),
                projection,
                operation.label(),
                edits.clone(),
            )?
        } else {
            if !edits.is_empty() {
                self.document()
                    .snapshot_without_history()
                    .apply(operation.label(), edits.clone())
                    .map_err(|error| error.to_string())?;
            }
            None
        };
        let items = draft
            .items
            .into_iter()
            .map(|item| {
                let node = self
                    .document()
                    .ast()
                    .node(item.node)
                    .ok_or("The selected control changed")?;
                Ok::<_, String>(ArrangementItem {
                    node: item.node,
                    control_type: node.local_name().into(),
                    name: node.xaml_name().map(str::to_owned),
                    before: item.before,
                    after: item.after,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut report = ArrangementPlan {
            model: String::new(),
            edit_count: edits.len(),
            parent: owner,
            layout: context.layout,
            operation,
            axis: draft.axis,
            gap: draft.gap,
            gaps: draft.gaps,
            spacing,
            items,
        };
        report.model = fingerprint(self, selection, &report, &edits)?;
        Ok(CheckedArrangement {
            report,
            edits,
            rust: prepared_rust,
        })
    }

    fn arrangement_targets<'a>(
        &'a self,
        selection: &[NodeId],
        map: Option<&RustLayoutMap<'a>>,
    ) -> Result<ArrangementSelection<'a>, String> {
        if !(2..=128).contains(&selection.len())
            || selection.iter().copied().collect::<BTreeSet<_>>().len() != selection.len()
        {
            return Err("Select two to 128 distinct authored siblings".into());
        }
        let owner = parent(self, selection[0])?;
        let panel = self
            .preview
            .unique_scenario_visual(owner)
            .map_err(|_| "Open the definition to arrange a panel with multiple rendered instances")?
            .and_then(|visual| visual.cast::<Panel>())
            .filter(|panel| {
                !panel.is_items_host()
                    && self
                        .layout_tools()
                        .is_builtin_adapter_for(self.document(), owner)
            })
            .ok_or("Select siblings of an authored arrangement panel")?;
        let native_type = panel.get_type();
        let layout = if std::ptr::eq(native_type, Canvas::TYPE) {
            ArrangementLayout::Canvas
        } else if std::ptr::eq(native_type, StackPanel::TYPE)
            || std::ptr::eq(native_type, ReversibleStackPanel::TYPE)
        {
            ArrangementLayout::Stack
        } else {
            return Err(
                "Select siblings of a native Canvas, StackPanel, or ReversibleStackPanel".into(),
            );
        };
        let mut targets = BTreeMap::new();
        for &node in selection {
            let target = LayoutTarget::find(self, node, map)?
                .ok_or("Select currently measured authored controls")?;
            self.ensure_layer_manipulable(node)?;
            if parent(self, node)? != owner
                || !target
                    .layout
                    .visual_parent()
                    .is_some_and(|parent| parent == panel)
            {
                return Err("Select direct authored siblings of the same native panel".into());
            }
            if !target.layout.is_effectively_visible() || !target.layout.is_arrange_valid() {
                return Err("Smart Arrangement needs visible arranged controls".into());
            }
            targets.insert(node, target);
        }
        let stack_order = panel
            .downcast_ref::<StackPanel>()
            .map(|stack| stack::ordered_members(self, owner, stack, &targets, map))
            .transpose()?;
        Ok(ArrangementSelection {
            owner,
            layout,
            targets,
            stack_order,
        })
    }
}

struct ArrangementSelection<'a> {
    owner: NodeId,
    layout: ArrangementLayout,
    targets: BTreeMap<NodeId, LayoutTarget<'a>>,
    stack_order: Option<Vec<NodeId>>,
}

fn fingerprint(
    session: &DesignerSession,
    selection: &[NodeId],
    report: &ArrangementPlan,
    edits: &[Edit],
) -> Result<String, String> {
    // Fingerprint the actual checked source plan as well as requested order and
    // measurements so an otherwise equal document cannot reuse an old draft.
    let mut state = DefaultHasher::new();
    session.instance_id.hash(&mut state);
    session.document_uri().hash(&mut state);
    session.document().revision().hash(&mut state);
    session.definition_scope_epoch().hash(&mut state);
    session.layer_view_epoch().hash(&mut state);
    Arc::as_ptr(&session.document().ast_snapshot()).hash(&mut state);
    selection.hash(&mut state);
    serde_json::to_string(&(report, edits))
        .map_err(|error| error.to_string())?
        .hash(&mut state);
    Ok(format!("{:016x}", state.finish()))
}
