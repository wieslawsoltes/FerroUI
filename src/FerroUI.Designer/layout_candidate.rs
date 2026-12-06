//! Lay out a scratch document without replacing the accepted canvas or publishing its source.
use crate::preview_stages::with_runtime_errors;
use crate::runtime::RuntimePreview;
use crate::{
    DesignerSession, PreviewStageExportOptions, PreviewStageImage, PreviewStatus,
    capture_preview_stage_png,
};
use ferroui_base::input::{IMouseDevice, MouseDevice};
use ferroui_base::layout::{HorizontalAlignment, LayoutHelper, VerticalAlignment};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::{Ref, Size, Visual};
use ferroui_controls::embedding::offscreen::{
    OffscreenTopLevel, OffscreenTopLevelImplBase, OffscreenTopLevelImplOverrides,
};
use ferroui_controls::{ContentControl, Control, ThemeVariantScope};
use ferroui_designer_core::{Document, NodeId};
use ferroui_designer_tools::Rect as LayoutRect;
use std::rc::Rc;
use std::sync::Arc;

pub(crate) struct LayoutCandidate {
    pub size: Size,
    pub bounds: Vec<(NodeId, LayoutRect)>,
    pub images: Option<(PreviewStageImage, PreviewStageImage)>,
}

pub(crate) fn accepted_size(session: &DesignerSession) -> Result<Size, String> {
    let active = &session.preview.host;
    let size = active.bounds().size();
    if [size.width, size.height]
        .into_iter()
        .any(|value| !value.is_finite() || !(1.0..=4096.0).contains(&value))
        || !active.is_measure_valid()
        || !active.is_arrange_valid()
    {
        return Err(
            "Wait for a settled artboard up to 4096 × 4096 before reviewing this layout".into(),
        );
    }
    Ok(size)
}

pub(crate) fn compare_checked(
    session: &DesignerSession,
    document: &Document,
    nodes: &[NodeId],
    images: bool,
    validate: impl FnOnce(&RuntimePreview) -> Result<(), String>,
) -> Result<LayoutCandidate, String> {
    let size = accepted_size(session)?;
    let active = &session.preview.host;
    let scope = ThemeVariantScope::new();
    let host = ContentControl::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // A separate native presentation source gives fractional layout values the same
        // physical-pixel rounding as the live artboard, including on high-DPI displays.
        let surface = CandidateSurface::new(size, LayoutHelper::get_layout_scale(active));
        scope.set_requested_theme_variant(active.actual_theme_variant());
        scope.set_flow_direction(active.flow_direction());
        scope.set_use_layout_rounding(active.use_layout_rounding());
        scope.set_use_winui_measure_rounding(active.use_winui_measure_rounding());
        host.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        host.set_vertical_content_alignment(VerticalAlignment::Stretch);
        scope.set_child(Some(host.clone().upcast()));
        surface.0.set_content(Some(Control::boxed(&scope)));
        session.preview.with_layout_candidate_sources(document, || {
            with_runtime_errors("layout comparison", || {
                let mut candidate = RuntimePreview::new_isolated_with_fixture(
                    host.clone(),
                    session.document_uri().into(),
                    document,
                    session.preview_host_options(),
                    session.design_fixture().map(str::to_owned),
                    session.definition_scope().cloned(),
                )?;
                match &candidate.status {
                    PreviewStatus::Ready { revision } if *revision == document.revision() => {}
                    PreviewStatus::Failed { message, .. } => return Err(message.clone()),
                    _ => return Err("The layout candidate did not accept the draft source".into()),
                }
                surface.0.update_layout();
                let measured = host.bounds().size();
                let scale = LayoutHelper::get_layout_scale(&host);
                let expected_scale = LayoutHelper::get_layout_scale(active);
                if measured != size || scale != expected_scale {
                    return Err(format!(
                        "The comparison measured {} × {} at scale {scale}. The accepted artboard is {} × {} at scale {expected_scale}.",
                        measured.width, measured.height, size.width, size.height,
                    ));
                }
                candidate.rebuild_map(document);
                validate(&candidate)?;
                let relative = host.clone().upcast::<Visual>();
                let bounds = nodes
                    .iter()
                    .map(|&id| {
                        let rect = candidate.bounds(id, &relative).ok_or(
                            "An authored control has no native bounds in the proposed layout",
                        )?;
                        let bounds = LayoutRect::new(rect.x, rect.y, rect.width, rect.height);
                        bounds.validate().map_err(|error| error.to_string())?;
                        Ok::<_, String>((id, bounds))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let images = images
                    .then(|| {
                        let scale = (1024.0 / size.width.max(size.height)).min(1.0);
                        let options = PreviewStageExportOptions { scale };
                        Ok::<_, String>((
                            capture_preview_stage_png(
                                &active.clone().upcast::<Control>(),
                                options,
                            )?,
                            capture_preview_stage_png(&host.clone().upcast::<Control>(), options)?,
                        ))
                    })
                    .transpose()?;
                Ok(LayoutCandidate {
                    size,
                    bounds,
                    images,
                })
            })
        })
    }));
    result.map_err(|_| "The native renderer could not lay out the proposed conversion")?
}

struct CandidateSurface(Ref<OffscreenTopLevel>);

impl CandidateSurface {
    fn new(size: Size, scale: f64) -> Self {
        let platform =
            OffscreenTopLevelImplBase::new(Rc::new(NonInteractiveSurface(MouseDevice::new())));
        platform.set_render_scaling(scale);
        platform.set_client_size(size);
        let root = OffscreenTopLevel::new(platform);
        // The layout manager arranges an offscreen root to its desired size.
        // Bind that size to the viewport even when the candidate content sizes to zero.
        root.set_use_layout_rounding(false);
        root.set_width(size.width);
        root.set_height(size.height);
        root.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        root.set_vertical_content_alignment(VerticalAlignment::Stretch);
        Self(root)
    }
}

impl Drop for CandidateSurface {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

struct NonInteractiveSurface(Rc<dyn IMouseDevice>);

impl OffscreenTopLevelImplOverrides for NonInteractiveSurface {
    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        Vec::new()
    }

    fn mouse_device(&self) -> Rc<dyn IMouseDevice> {
        self.0.clone()
    }
}
