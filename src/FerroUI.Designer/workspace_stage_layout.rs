//! Compare an accepted Design measurement with the mounted card's native layout.
use super::DesignerWorkspace;
use crate::{PreviewSourceAnchor, PreviewStageId};
use ferroui_base::Ref;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_controls::{
    ColumnDefinitions, Control, Flyout, Grid, ScrollViewer, StackPanel, TextBlock,
};
use ferroui_designer_core::{Ast, NodeId};
use ferroui_inspect::{LayoutBounds, LayoutProperty, LayoutSample};
use serde::Serialize;
use std::{rc::Rc, sync::Arc};

pub(super) struct DesignBaseline {
    node: NodeId,
    label: String,
    uri: String,
    revision: u64,
    generation: u64,
    ast: Arc<Ast>,
    anchor: PreviewSourceAnchor,
    sample: LayoutSample,
}

#[derive(Serialize)]
pub(crate) struct StageLayoutComparison {
    node: NodeId,
    label: String,
    source_uri: String,
    source_revision: u64,
    stage: PreviewStageId,
    epoch: u64,
    stage_name: String,
    design: LayoutSample,
    reference: LayoutSample,
}

impl DesignerWorkspace {
    pub(super) fn capture_stage_design_layout(&self) {
        let accepted = (|| {
            let session = self.session.borrow();
            let [node] = session.selection() else {
                return Err("Select one authored control in Design, then open Stages.".into());
            };
            if self.pending_source.get()
                || self.runtime_selection.get().is_some()
                || !session.preview_host().is_effectively_visible()
            {
                return Err(
                    "Select a current authored control in Design, then open Stages.".into(),
                );
            }
            let document = session.document();
            let Some(element) = document.ast().node(*node) else {
                return Err("The selected control has no current authored source.".into());
            };
            Ok(DesignBaseline {
                node: *node,
                label: element
                    .xaml_name()
                    .unwrap_or_else(|| element.local_name())
                    .to_owned(),
                uri: session.document_uri().into(),
                revision: document.revision(),
                generation: session.generation(),
                ast: document.ast_snapshot(),
                anchor: PreviewSourceAnchor::capture(document, *node)?,
                sample: session.layout_sample(*node)?,
            })
        })();
        *self.preview_stages.design_layout.borrow_mut() = Some(accepted);
    }

    pub(crate) fn compare_preview_stage_layout(
        &self,
        node: NodeId,
        id: PreviewStageId,
        epoch: u64,
    ) -> Result<StageLayoutComparison, String> {
        if !self.preview_stages_visible() || self.preview_prototype_playback().is_some() {
            return Err("Open Stages to compare the accepted Design selection.".into());
        }
        let stage = self.accepted_preview_stage(id, epoch)?;
        if !self
            .preview_stage_control(id)
            .is_some_and(|control| control.is_effectively_visible())
        {
            return Err("Show this stage on the board before comparing its layout.".into());
        }
        let model = self.preview_stage_model();
        let design = self.preview_stages.design_layout.borrow();
        let baseline = design
            .as_ref()
            .ok_or("Select one authored control in Design, then open Stages.")?
            .as_ref()
            .map_err(Clone::clone)?;
        {
            let session = self.session.borrow();
            let document = session.document();
            if self.pending_source.get()
                || !session.authored_is_valid()
                || self.runtime_selection.get().is_some()
                || session.selection() != [node]
                || baseline.node != node
                || baseline.generation != session.generation()
                || baseline.uri != session.document_uri()
                || baseline.revision != document.revision()
                || !Arc::ptr_eq(&baseline.ast, &document.ast_snapshot())
            {
                return Err("The Design selection or source changed. Reselect the control in Design and reopen Stages.".into());
            }
        }
        if stage.configuration.source_uri != baseline.uri
            || !self.preview_stage_source_is_current(id)
        {
            return Err("Choose a ready stage for the current Design source and RSX invocation, if applicable.".into());
        }
        let (reference, revision) =
            self.preview_stages
                .board
                .borrow()
                .layout_sample(id, epoch, &baseline.anchor)?;
        if revision != baseline.revision || model != self.preview_stage_model() {
            return Err("The source or preview changed during layout comparison. Reopen the current comparison.".into());
        }
        Ok(StageLayoutComparison {
            node,
            label: baseline.label.clone(),
            source_uri: baseline.uri.clone(),
            source_revision: revision,
            stage: id,
            epoch,
            stage_name: stage.configuration.name,
            design: baseline.sample.clone(),
            reference,
        })
    }

    pub(super) fn show_stage_layout_comparison(
        self: &Rc<Self>,
        id: PreviewStageId,
        epoch: u64,
        anchor: &Control,
    ) -> Result<(), String> {
        let node = {
            let session = self.session.borrow();
            let [node] = session.selection() else {
                return Err("Select one authored control in Design, then open Stages.".into());
            };
            *node
        };
        let report = self.compare_preview_stage_layout(node, id, epoch)?;
        if let Some(old) = self.preview_stages.flyout.borrow().as_ref() {
            old.hide();
        }
        let flyout = Flyout::new();
        flyout.flyout_presenter_classes().add("designer-chrome");
        flyout.set_content(Some(Control::boxed(comparison_content(&report))));
        *self.preview_stages.flyout.borrow_mut() = Some(flyout.clone());
        flyout.show_at(anchor);
        Ok(())
    }
}

fn comparison_content(report: &StageLayoutComparison) -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_width(550.0);
    panel.set_spacing(6.0);
    let title = text(&format!("Layout Comparison · {}", report.label));
    title.set_font_weight(FontWeight::SemiBold);
    panel.children().add(title.upcast::<Control>());
    add_row(&panel, "Logical units", "Design", &report.stage_name);
    let (design, stage) = (&report.design, &report.reference);
    let viewport = |sample: &LayoutSample| {
        format!(
            "{:.2} × {:.2}",
            sample.viewport.width, sample.viewport.height
        )
    };
    let state = |sample: &LayoutSample| if sample.visible { "Visible" } else { "Hidden" };
    add_row(&panel, "Viewport", &viewport(design), &viewport(stage));
    add_row(&panel, "Visibility", state(design), state(stage));
    for (name, first, second) in [
        ("Border box", design.border, stage.border),
        ("Content box", design.content, stage.content),
        ("Padding box", design.padding, stage.padding),
        ("Margin box", design.margin, stage.margin),
    ] {
        add_row(&panel, name, &bounds(first), &bounds(second));
    }
    let properties = text("Effective properties and origins");
    properties.set_font_weight(FontWeight::SemiBold);
    panel.children().add(properties.upcast::<Control>());
    let names = design
        .properties
        .iter()
        .chain(&stage.properties)
        .map(|property| property.name.as_str());
    let mut shown = std::collections::BTreeSet::new();
    for name in names.filter(|name| shown.insert(*name)) {
        let find =
            |set: &LayoutSample| property(set.properties.iter().find(|field| field.name == name));
        add_row(&panel, name, &find(design), &find(stage));
    }
    let scroll = ScrollViewer::new();
    scroll.set_max_height(420.0);
    scroll.set_content(Some(Control::boxed(panel.upcast::<Control>())));
    scroll.upcast()
}

fn add_row(panel: &StackPanel, name: &str, design: &str, stage: &str) {
    let row = Grid::new();
    row.set_column_definitions(
        ColumnDefinitions::parse("130,*,*").expect("Static layout comparison columns"),
    );
    for (column, value) in [(0, name), (1, design), (2, stage)] {
        let label = text(value);
        Grid::set_column(&label, column);
        row.children().add(label.upcast::<Control>());
    }
    panel.children().add(row.upcast::<Control>());
}

fn text(value: &str) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_text(Some(value));
    text.set_text_wrapping(TextWrapping::Wrap);
    text
}

fn bounds(rect: LayoutBounds) -> String {
    format!(
        "({:.2}, {:.2}) · {:.2} × {:.2}",
        rect.x, rect.y, rect.width, rect.height
    )
}

fn property(property: Option<&LayoutProperty>) -> String {
    let Some(property) = property else {
        return "—".into();
    };
    let value = match (property.name.as_str(), property.value.as_str()) {
        ("Width" | "Height", "NaN") => "Auto",
        ("MaxWidth" | "MaxHeight", "inf") => "Unbounded",
        (_, value) => value,
    };
    property.origin.as_ref().map_or_else(
        || value.to_owned(),
        |origin| format!("{value} · {}", origin.label),
    )
}
