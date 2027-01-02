use crate::protocol::{Bounds, DefinitionInfo, Image, Render, Source};
use crate::rsx_animation::AuthoredRsxFrame;
use crate::rsx_placement::PlacementPolicy;
use base64::{engine::general_purpose::STANDARD, Engine};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Application, ContentControl, Window, WindowDecorations};
use ferroui_designer::{
    capture_preview_stage_png, DesignerSession, LayerViewState, PreviewHostOptions, PreviewStatus,
    PreviewEnvironment, PreviewStageMode, PreviewStageSpec, PreviewTheme,
};
use ferroui_designer_core::NodeId;
use ferroui_designer_project::RustModuleSources;
use ferroui_platform_integration::HarfBuzzApplicationExtensions;
use ferroui_platform_integration::headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
use ferroui_inspect::TreeKind;
use ferroui_markup_xaml::source_overlay::SourceSnapshot;
use ferroui_markup_xaml::styling::StyleInclude;
use ferroui_platform_integration::VelloApplicationExtensions;
use serde::Serialize;
use std::collections::BTreeMap;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct Renderer {
    app: Ref<Application>,
    pub(crate) stage: Option<Stage>,
    source_only: Option<SourceFrame>,
    item_template_scope: Option<RetainedItemTemplate>,
    pub(crate) accepted_rust_module_document: Option<String>,
}

/// The native renderer can lack a registered custom control while the
/// language projection still supplies a valid source edit model.
struct SourceFrame {
    token: u64,
    document: Source,
    modules: Option<Rc<RustModuleSources>>,
}

struct RetainedItemTemplate {
    uri: String,
    project: Option<u64>,
    scope: ferroui_designer::ItemTemplateScopeSnapshot,
}

pub(crate) struct Stage {
    pub(crate) session: Rc<RefCell<DesignerSession>>,
    pub(crate) studio: ferroui_designer::mcp::DesignerMcp,
    pub(crate) token: u64,
    pub(crate) project: Option<u64>,
    language: crate::protocol::Language,
    design_time_data: bool,
    fixture: Option<String>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    theme: PreviewTheme,
    pub(crate) placement_policy: Option<PlacementPolicy>,
    pub(crate) authored_rsx: Option<AuthoredRsxFrame>,
    pub(crate) rsx_spacing: Option<crate::spacing::RsxOwners>,
    pub(crate) project_assets: Vec<ferroui_designer::DesignerAsset>,
    pub(crate) assets: ferroui_designer::PreviewAssets,
    pub(crate) sources: SourceSnapshot,
    pub(crate) canvas_snap: RefCell<Option<crate::canvas_snap::PreparedSnap>>,
    _window: PreviewWindow,
}

impl Stage {
    pub(crate) fn capture_definition(&self, session: &DesignerSession) -> Result<PreviewStageSpec, String> {
        if self.authored_rsx.is_some() {
            return Err("Open an authored XAML definition to pin it to Stages".into());
        }
        let mut stage = self.sources.run(|| session.capture_preview_definition_stage(PreviewEnvironment {
            width: self.width.into(),
            height: self.height.into(),
            theme: self.theme,
            ..Default::default()
        }, PreviewStageMode::Select))?;
        stage.configuration.pinned = true;
        Ok(stage)
    }

    pub(crate) fn definition_info(&self, session: &DesignerSession) -> Option<DefinitionInfo> {
        let scope = session.definition_scope()?;
        Some(DefinitionInfo {
            title: scope.title.clone(),
            kind: scope.kind,
            stageable: self.capture_definition(session).is_ok(),
        })
    }

    pub(crate) fn rust_modules(
        &self,
        source: &crate::protocol::Source,
    ) -> Option<Rc<RustModuleSources>> {
        let rust = self.authored_rsx.as_ref()?;
        if rust.uri != source.uri || rust.source() != source.source || self.project != source.project {
            return None;
        }
        rust.module_sources()
    }
}

pub(crate) struct Frame {
    pub(crate) image: Image,
    pub(crate) bounds: BTreeMap<NodeId, Bounds>,
    pub(crate) notices: Vec<String>,
    pub(crate) timeline_pose: Option<ferroui_designer::TimelinePreviewPose>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Presentation {
    image: Image,
    nodes: Vec<PresentedNode>,
    notices: Vec<String>,
    selection: Vec<NodeId>,
    definition_scope: Option<NodeId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    definition_info: Option<DefinitionInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layer_view: Option<LayerViewState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) timeline_position: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) timeline_targets: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) transition_position: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) open_definition: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) open_rust_template: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) return_to_consumer: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PresentedNode {
    id: NodeId,
    bounds: Option<Bounds>,
    can_move: bool,
    can_insert: bool,
    selectable: bool,
}

impl Renderer {
    pub(crate) fn new() -> Self {
        let builder = AppBuilder::configure::<Application>()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..Default::default()
            })
            .use_vello()
            .use_harfbuzz()
            .setup_without_starting();
        let app = builder.instance().expect("headless app setup");
        ferroui_controls_treedatagrid::register_types();
        ferroui_themes_winui::register_types();
        app.styles()
            .add(ferroui_themes_winui::WinUITheme::new().as_style());
        let table_styles = StyleInclude::new(None);
        table_styles.set_source(Some(
            "ferres://FerroUI.Controls.TreeDataGrid/Themes/Generic.xaml"
                .parse()
                .expect("built-in TreeDataGrid style URI"),
        ));
        app.styles().add(table_styles.as_style());
        Self {
            app,
            stage: None,
            source_only: None,
            item_template_scope: None,
            accepted_rust_module_document: None,
        }
    }

    pub(crate) fn take_stage(&mut self) -> Option<Stage> {
        let stage = self.stage.take()?;
        {
            let session = stage.session.borrow();
            self.item_template_scope = session.item_template_scope_snapshot().map(|scope| {
                RetainedItemTemplate {
                    uri: session.document_uri().into(),
                    project: stage.project,
                    scope,
                }
            });
        }
        Some(stage)
    }

    pub(crate) fn retire_frame(&mut self, input: &Render) {
        self.take_stage();
        self.source_only = None;
        if self.item_template_scope.as_ref().is_some_and(|saved| {
            saved.uri != input.document.uri
                || saved.project != input.document.project
                || input.document.language != crate::protocol::Language::Xaml
        }) {
            self.item_template_scope = None;
        }
    }

    pub(crate) fn retain_source_frame(&mut self, input: &Render, modules: Option<RustModuleSources>) {
        self.source_only = Some(SourceFrame {
            token: input.frame,
            document: input.document.clone(),
            modules: modules.map(Rc::new),
        });
    }

    pub(crate) fn rust_modules_for_edit(
        &self, token: u64, source: &Source,
    ) -> Result<Option<Rc<RustModuleSources>>, String> {
        match self.stage(token) {
            Ok(stage) => Ok(stage.rust_modules(source)),
            Err(error) => self.source_only.as_ref()
                .filter(|accepted| accepted.token == token && &accepted.document == source)
                .map(|accepted| accepted.modules.clone())
                .ok_or(error),
        }
    }

    pub(crate) fn retire_project(&mut self, project: u64) {
        if self.stage.as_ref().is_some_and(|stage| stage.project == Some(project)) {
            self.stage = None;
        }
        if self.source_only.as_ref().is_some_and(|frame| frame.document.project == Some(project)) {
            self.source_only = None;
        }
    }

    pub(crate) fn render(
        &mut self,
        input: &Render,
        xaml: &ferroui_designer_core::Document,
        sources: SourceSnapshot,
        includes: ferroui_designer_project::PreviewIncludes,
        assets: ferroui_designer::PreviewAssets,
        layers: Option<&LayerViewState>,
    ) -> Result<Frame, String> {
        if !(64..=1536).contains(&input.width) || !(64..=1536).contains(&input.height) {
            return Err("Preview width and height must be between 64 and 1536".into());
        }
        let theme = input.theme.unwrap_or(if input.dark {
            PreviewTheme::Dark
        } else {
            PreviewTheme::Light
        });
        let design_time_data = input
            .design_data
            .as_ref()
            .is_none_or(|data| data.enabled);
        let fixture = input
            .design_data
            .as_ref()
            .and_then(|data| data.fixture.clone());

        // Fast stateful path: reuse the live Stage, DesignerSession, and PreviewWindow
        // when editing the same document/project/options with unchanged external includes
        // and packaged assets, patching live controls in place and preserving GPU surfaces.
        let can_reuse = self.item_template_scope.is_none()
            && self.stage.as_ref().is_some_and(|stage| {
                let theme_changed = stage.theme != theme;
                let static_theme_risk = theme_changed
                    && (xaml.source().contains("StaticResource")
                        || !stage.sources.requested_uris().is_empty());
                !static_theme_risk
                    && stage.project == input.document.project
                    && stage.language == input.document.language
                    && stage.design_time_data == design_time_data
                    && stage.fixture == fixture
                    && stage.sources.requested_sources_match(&sources)
                    && !stage.assets.has_changed(includes.packaged_assets())
                    && {
                        let session = stage.session.borrow();
                        session.document_uri() == input.document.uri
                            && session.definition_scope().is_none()
                            && session.design_time_enabled() == design_time_data
                            && session.design_fixture() == fixture.as_deref()
                    }
            });
        if can_reuse {
            let resolved_theme = theme.resolve()?;
            self.app.set_requested_theme_variant(resolved_theme);
            if let Some(stage) = self.stage.as_mut() {
                if stage.width != input.width || stage.height != input.height {
                    stage._window.0.set_width(f64::from(input.width));
                    stage._window.0.set_height(f64::from(input.height));
                    stage.width = input.width;
                    stage.height = input.height;
                }
                sources.preserve_requested_from(&stage.sources);
                assets.preserve_inputs_from(&stage.assets);
                stage.theme = theme;
                stage.token = input.frame;
                stage.sources = sources.clone();
                stage.assets = assets.clone();
                stage.canvas_snap.replace(None);
                stage.studio.invalidate_spacing();
                let mut session = stage.session.borrow_mut();
                session.set_accepted_preview_includes(includes);
                session.sync_shader_reloads();
                session.adopt_document_preserving_preview(xaml.clone());
                match session.preview_status() {
                    PreviewStatus::Ready { .. } => (),
                    PreviewStatus::InvalidSource { .. } => {
                        return Err("Repair the source syntax to resume preview".into());
                    }
                    PreviewStatus::Failed { message, .. } => {
                        return Err(message.clone());
                    }
                }
                if let Some(layers) = layers.filter(|layers| !layers.is_empty()) {
                    session.restore_persisted_layer_view(layers);
                }
                if let Some(targets) = &input.timeline_targets {
                    session.restore_timeline_targets(targets);
                }
                let pose = input
                    .timeline_pose
                    .as_ref()
                    .map(|pose| session.restore_timeline_preview_pose(pose));
                let mut frame = capture(&mut session)?;
                match pose {
                    Some(Ok(pose)) => frame.timeline_pose = pose,
                    Some(Err(error)) => frame.notices.push(format!("Animation preview: {error}")),
                    None => {}
                }
                self.source_only = None;
                return Ok(frame);
            }
        }

        self.retire_frame(input);
        self.app.set_requested_theme_variant(theme.resolve()?);
        let host = ContentControl::new();
        host.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        host.set_vertical_content_alignment(VerticalAlignment::Stretch);
        let options = PreviewHostOptions {
            design_time_data,
            ..Default::default()
        };
        let mut session = DesignerSession::with_document_preview_fixture(
            xaml.clone(),
            host.clone(),
            input.document.uri.clone(),
            options,
            fixture.clone(),
        )?;
        match session.preview_status() {
            PreviewStatus::Ready { .. } => (),
            PreviewStatus::InvalidSource { .. } => {
                return Err("Repair the source syntax to resume preview".into())
            }
            PreviewStatus::Failed { message, .. } => return Err(message.clone()),
        }
        session.set_accepted_preview_includes(includes);
        let window = PreviewWindow(Window::new());
        window.0.set_window_decorations(WindowDecorations::None);
        window.0.set_width(f64::from(input.width));
        window.0.set_height(f64::from(input.height));
        window.0.set_content(Some(Rc::new(host.clone())));
        window.0.show();
        if let Some(layers) = layers.filter(|layers| !layers.is_empty()) {
            session.restore_persisted_layer_view(layers);
        }
        let item_template_error = self
            .item_template_scope
            .as_ref()
            .and_then(|saved| session.restore_item_template_scope(&saved.scope).err());
        if let Some(targets) = &input.timeline_targets {
            session.restore_timeline_targets(targets);
        }
        let pose = input.timeline_pose.as_ref().map(|pose| session.restore_timeline_preview_pose(pose));
        let mut frame = capture(&mut session)?;
        if let Some(error) = item_template_error {
            frame.notices.push(format!("Item template preview: {error}"));
        }
        match pose {
            Some(Ok(pose)) => frame.timeline_pose = pose,
            Some(Err(error)) => frame.notices.push(format!("Animation preview: {error}")),
            None => {}
        }
        let session = Rc::new(RefCell::new(session));
        self.stage = Some(Stage {
            studio: ferroui_designer::mcp::DesignerMcp::new(&session),
            session,
            token: input.frame,
            project: input.document.project,
            language: input.document.language,
            design_time_data,
            fixture,
            width: input.width,
            height: input.height,
            theme,
            placement_policy: None,
            authored_rsx: None,
            rsx_spacing: None,
            project_assets: Vec::new(),
            assets,
            sources,
            canvas_snap: RefCell::new(None),
            _window: window,
        });
        self.item_template_scope = None;
        Ok(frame)
    }

    pub(crate) fn present(&mut self, next: u64, include_layers: bool) -> Result<Presentation, String> {
        let stage = self.stage.as_mut().ok_or("Render the design first")?;
        stage.token = next;
        stage.studio.invalidate_spacing();
        let mut session = stage.session.borrow_mut();
        let frame = stage.sources.run(|| capture(&mut session))?;
        let nodes = session
            .document()
            .ast()
            .elements()
            .map(|node| PresentedNode {
                id: node.id,
                bounds: frame.bounds.get(&node.id).copied(),
                can_move: session.can_move_outline_node(node.id)
                    && stage.placement_policy.as_ref().is_none_or(|policy| {
                        node.parent.is_some_and(|parent| policy.editable_children(parent))
                    }),
                can_insert: session.can_insert_outline_child(node.id)
                    && stage.placement_policy.as_ref().is_none_or(|policy| policy.editable_children(node.id)),
                selectable: session.can_canvas_select(node.id),
            })
            .collect();
        Ok(Presentation {
            image: frame.image,
            nodes,
            notices: frame.notices,
            selection: session.selection().to_vec(),
            definition_scope: session.definition_scope().map(|scope| scope.node),
            definition_info: stage.definition_info(&session),
            layer_view: include_layers.then(|| session.persist_layer_view()),
            timeline_position: None,
            timeline_targets: None,
            transition_position: None,
            open_definition: None,
            open_rust_template: None,
            return_to_consumer: None,
        })
    }
}

pub(crate) fn capture(session: &mut DesignerSession) -> Result<Frame, String> {
        let host = session.preview_host();
        Dispatcher::ui_thread().run_jobs(None);
        host.update_layout();
        session.refresh_runtime_mapping();
        let control = host.upcast();
        let png = capture_preview_stage_png(&control, Default::default())?;
        let bounds: BTreeMap<NodeId, Bounds> = session
            .runtime_tree(TreeKind::Visual)
            .into_iter()
            .filter_map(|node| {
                let id = node.source_id?;
                let rect = node.bounds?;
                [rect.x, rect.y, rect.width, rect.height]
                    .iter()
                    .all(|v| v.is_finite())
                    .then_some((
                        id,
                        Bounds {
                            x: rect.x,
                            y: rect.y,
                            width: rect.width,
                            height: rect.height,
                        },
                    ))
            })
            .collect();
        let notices = session.preview_notices().to_vec();
        Ok(Frame {
            timeline_pose: None,
            image: Image {
                png: STANDARD.encode(png.png),
                width: png.pixel_width,
                height: png.pixel_height,
            },
            bounds,
            notices,
        })
}

// The headless window roots layout and styles for the duration of capture.
struct PreviewWindow(Ref<Window>);

impl Drop for PreviewWindow {
    fn drop(&mut self) {
        self.0.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Language, Render, Source};
    use crate::snapshot;
    use ferroui_controls::{CheckBox, StackPanel, TextBlock};
    use ferroui_designer_language::Position;
    use ferroui_markup_xaml::FromXamlObject;

    fn render_request(source: &str, dark: bool, width: u32, height: u32, frame: u64) -> Render {
        Render {
            document: Source {
                language: Language::Xaml,
                uri: "file:///workspace/PreviewCard.xaml".into(),
                source: source.into(),
                caret: Position { line: 0, character: 0 },
                project: None,
            },
            width,
            height,
            dark,
            theme: None,
            frame,
            workspace_root: None,
            local_sources: Vec::new(),
            rust_project: None,
            design_data: None,
            layer_view: None,
            timeline_pose: None,
            timeline_targets: None,
        }
    }

    #[test]
    fn consecutive_renders_reuse_live_stage_window_and_controls_in_place() {
        let mut renderer = Renderer::new();
        let xaml_v1 = r#"<StackPanel xmlns="https://github.com/ferroui" Spacing="6">
            <TextBlock Name="Title" Text="Preview V1"/>
            <CheckBox Name="KeepState"/>
        </StackPanel>"#;
        let snap1 = snapshot::render(
            &mut renderer,
            &render_request(xaml_v1, false, 320, 240, 1),
            None,
        )
        .expect("initial render");
        assert!(snap1.image.is_some());

        let (session1, window1, panel1, title1, check1) = {
            let stage = renderer.stage.as_ref().expect("stage created");
            let session = stage.session.borrow();
            let host = session.preview_host();
            let panel = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
            let title = panel.children().get(0).cast::<TextBlock>().unwrap();
            let check = panel.children().get(1).cast::<CheckBox>().unwrap();
            check.set_is_checked(Some(true));
            (
                Rc::clone(&stage.session),
                stage._window.0.clone(),
                panel,
                title,
                check,
            )
        };

        // Second render edits literal properties, switches to dark theme, and resizes.
        let xaml_v2 = xaml_v1
            .replace("Spacing=\"6\"", "Spacing=\"14\"")
            .replace("Preview V1", "Preview V2");
        let snap2 = snapshot::render(
            &mut renderer,
            &render_request(&xaml_v2, true, 400, 280, 2),
            None,
        )
        .expect("second render");
        assert!(snap2.image.is_some());

        let stage2 = renderer.stage.as_ref().expect("stage retained");
        assert!(
            Rc::ptr_eq(&stage2.session, &session1),
            "DesignerSession must be reused across compatible edits"
        );
        assert!(
            stage2._window.0.ptr_eq(&window1),
            "PreviewWindow must not be destroyed and recreated"
        );
        assert_eq!(stage2.width, 400);
        assert_eq!(stage2.height, 280);

        let session2 = stage2.session.borrow();
        assert!(session2.last_reload_patched_in_place());
        let panel2 =
            Ref::<StackPanel>::from_xaml_object(&session2.preview_host().content().unwrap())
                .unwrap();
        assert!(panel2.ptr_eq(&panel1));
        assert_eq!(panel2.spacing(), 14.0);
        assert_eq!(title1.text().as_deref(), Some("Preview V2"));
        assert_eq!(check1.is_checked(), Some(true));
    }
}

