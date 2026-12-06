//! Read-only metrics for the native scrolling owner of one authored visual.
use crate::{DesignerSession, PreviewStatus};
use ferroui_base::{Ref, Visual};
use ferroui_controls::ScrollViewer;
use ferroui_controls::presenters::ScrollContentPresenter;
use ferroui_controls::primitives::{ScrollBarVisibility, as_logical_scrollable};
use ferroui_designer_core::NodeId;
use ferroui_inspect::Inspector;
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScrollAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScrollUnits {
    Pixels,
    Logical,
    Native,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScrollLayoutModel {
    pub(crate) node: NodeId,
    pub(crate) owner: NodeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    pub(crate) units: ScrollUnits,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) viewport_bounds: Option<ScrollViewportBounds>,
    pub(crate) axes: [ScrollAxisLayout; 2],
}

#[derive(Serialize)]
pub(crate) struct ScrollViewportBounds {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScrollAxisLayout {
    pub(crate) axis: ScrollAxis,
    pub(crate) viewport: f64,
    pub(crate) extent: f64,
    pub(crate) offset: f64,
    pub(crate) overflow: f64,
    pub(crate) visible_fraction: f64,
    pub(crate) start_fraction: f64,
    pub(crate) policy: &'static str,
}

impl DesignerSession {
    pub(crate) fn scroll_layout_model(
        &self,
        node: NodeId,
    ) -> Result<Option<ScrollLayoutModel>, String> {
        if !self.authored_is_valid()
            || !matches!(self.preview_status(), PreviewStatus::Ready { revision } if *revision == self.document().revision())
        {
            return Err(
                "Wait for the current design preview before inspecting scroll layout".into(),
            );
        }
        Ok(self.measured_scroll_layout(node))
    }

    fn measured_scroll_layout(&self, node: NodeId) -> Option<ScrollLayoutModel> {
        let ast = self.document().ast();
        let in_scope = |id| {
            self.definition_scope()
                .is_none_or(|scope| scope.node == id || ast.is_descendant_of(id, scope.node))
        };
        if !ast.node(node)?.is_element() || !in_scope(node) {
            return None;
        }
        let visual = self.preview.visual(node)?;
        // The actual closest scrolling ancestor is authoritative. A generated
        // inner owner must not be attributed to an authored outer ScrollViewer.
        let viewer = visual.find_ancestor_of_type::<ScrollViewer>(true)?;
        let owner = self.preview.source_id(&viewer)?;
        let source = ast.node(owner).filter(|source| source.is_element())?;
        if !in_scope(owner)
            || !(node == owner || ast.is_descendant_of(node, owner))
            || !viewer.is_arrange_valid()
            || !self
                .preview
                .visual(owner)
                .is_some_and(|visual| visual == viewer)
        {
            return None;
        }
        let unique = self.preview.unique_scenario_visual(node).ok().flatten()?;
        if unique != visual {
            return None;
        }
        let viewport = viewer.viewport();
        let extent = viewer.extent();
        let offset = viewer.offset();
        let horizontal = ScrollAxisLayout::measure(
            ScrollAxis::Horizontal,
            viewport.width,
            extent.width,
            offset.x,
            viewer.horizontal_scroll_bar_visibility(),
        )?;
        let vertical = ScrollAxisLayout::measure(
            ScrollAxis::Vertical,
            viewport.height,
            extent.height,
            offset.y,
            viewer.vertical_scroll_bar_visibility(),
        )?;
        let presenter = owned_presenter(&viewer);
        let units = presenter
            .as_deref()
            .map_or(ScrollUnits::Native, |presenter| {
                if presenter
                    .child()
                    .as_ref()
                    .and_then(|child| as_logical_scrollable(child))
                    .is_some_and(|child| child.is_logical_scroll_enabled())
                {
                    ScrollUnits::Logical
                } else {
                    ScrollUnits::Pixels
                }
            });
        let artboard = self.preview.host.clone().upcast::<Visual>();
        Some(ScrollLayoutModel {
            node,
            owner,
            name: source.xaml_name().map(str::to_owned),
            units,
            viewport_bounds: presenter.and_then(|presenter| viewport_bounds(presenter, &artboard)),
            axes: [horizontal, vertical],
        })
    }
}

impl ScrollAxisLayout {
    fn measure(
        axis: ScrollAxis,
        viewport: f64,
        extent: f64,
        offset: f64,
        policy: ScrollBarVisibility,
    ) -> Option<Self> {
        if ![viewport, extent, offset]
            .into_iter()
            .all(|value| value.is_finite() && value >= 0.0)
        {
            return None;
        }
        let (visible_fraction, start_fraction) = if extent > 0.0 {
            let visible = (viewport / extent).min(1.0);
            (visible, (offset / extent).min(1.0 - visible))
        } else {
            (1.0, 0.0)
        };
        Some(Self {
            axis,
            viewport,
            extent,
            offset,
            overflow: (extent - viewport).max(0.0),
            visible_fraction,
            start_fraction,
            policy: match policy {
                ScrollBarVisibility::Disabled => "Disabled",
                ScrollBarVisibility::Auto => "Auto",
                ScrollBarVisibility::Hidden => "Hidden",
                ScrollBarVisibility::Visible => "Visible",
            },
        })
    }
}

fn owned_presenter(viewer: &Ref<ScrollViewer>) -> Option<Ref<ScrollContentPresenter>> {
    let presenter = viewer.presenter()?.cast::<ScrollContentPresenter>()?;
    let owner = presenter.find_ancestor_of_type::<ScrollViewer>(false)?;
    (owner == *viewer).then_some(presenter)
}

fn viewport_bounds(
    presenter: Ref<ScrollContentPresenter>,
    artboard: &Ref<Visual>,
) -> Option<ScrollViewportBounds> {
    if !presenter.is_arrange_valid() {
        return None;
    }
    let rect = Inspector::box_model(&presenter.upcast::<Visual>(), artboard)
        .ok()?
        .border;
    if rect.width <= 0.0
        || rect.height <= 0.0
        || ![
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            rect.right(),
            rect.bottom(),
        ]
        .into_iter()
        .all(f64::is_finite)
    {
        return None;
    }
    Some(ScrollViewportBounds {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    })
}
