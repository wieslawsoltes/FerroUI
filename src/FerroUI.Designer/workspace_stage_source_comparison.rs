use super::DesignerWorkspace;
use crate::{icons, PreviewStageId};
use ferroui_base::{
    threading::{DispatcherPriority, DispatcherTimer},
    Ref,
};
use ferroui_controls::{
    automation::{AutomationLiveSetting, AutomationProperties},
    Button, Control, TextBlock, TextBox, Window,
};
use ferroui_designer_project::{
    file_path,
    source_comparison::{compare, Request, SourceComparison},
};
use ferroui_markup_xaml::FromXamlObject;
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::{rc::Rc, time::Duration};

impl DesignerWorkspace {
    fn stage_source_comparison_request(
        &self,
        id: PreviewStageId,
        epoch: u64,
        reference: String,
    ) -> Result<Request, String> {
        let stage = self.accepted_preview_stage(id, epoch)?;
        let uri = &stage.configuration.source_uri;
        let path = file_path(uri).map_err(|error| error.to_string())?;
        let identity = crate::workspace::project::document_identity(uri)?;
        let session = self.session.borrow();
        let project = self.project.borrow();
        let current = if crate::workspace::project::document_identity(session.document_uri())
            .ok()
            .as_ref()
            == Some(&identity)
        {
            if self.pending_source.get() {
                self.source.text().unwrap_or_default()
            } else {
                session.authored_source().to_owned()
            }
        } else {
            project
                .tabs
                .get(&identity)
                .ok_or("Open the stage source before comparing it")?
                .source()
                .to_owned()
        };
        let workspace = project
            .workspace
            .as_ref()
            .map(|project| project.solution.root.clone())
            .or_else(|| path.parent().map(std::path::Path::to_path_buf))
            .ok_or("Choose a file-backed stage to compare source")?;
        Ok(Request {
            workspace,
            path,
            reference,
            current,
        })
    }

    #[cfg(feature = "mcp")]
    pub(crate) fn compare_stage_source(
        &self,
        id: PreviewStageId,
        epoch: u64,
        reference: String,
    ) -> Result<SourceComparison, String> {
        compare(self.stage_source_comparison_request(id, epoch, reference)?)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn show_stage_source_comparison(
        self: &Rc<Self>,
        id: PreviewStageId,
        epoch: u64,
        initial: Option<&SourceComparison>,
    ) -> Result<(), String> {
        self.accepted_preview_stage(id, epoch)?;
        if cfg!(target_arch = "wasm32") {
            return Err("Source comparison requires local Git on the native Studio host".into());
        }
        let loaded = FerroRuntimeXamlLoader::load(
            include_str!("StageSourceComparison.xaml"),
            None,
            None,
            None,
            false,
        )
        .map_err(|error| error.to_string())?;
        let root = Ref::<Control>::from_xaml_object(&loaded)
            .ok_or("Could not open the source comparison")?;
        root.styles().add(crate::designer_chrome_style()?);
        AutomationProperties::set_live_setting(
            &root.get_control::<TextBlock>("StageSourceStatus"),
            AutomationLiveSetting::Polite,
        );
        let compare_button = root.get_control::<Button>("CompareStageSource");
        compare_button.set_content(Some(Control::boxed(icons::vector_icon(
            icons::SOURCE,
            14.0,
        ))));
        if let Some(initial) = initial {
            root.get_control::<TextBox>("StageSourceReference")
                .set_text(Some(&initial.reference));
            present(&root, initial);
        }
        let workspace = Rc::downgrade(self);
        let weak_root = root.downgrade();
        compare_button.click(move |_, _| {
            let (Some(workspace), Some(root)) = (workspace.upgrade(), weak_root.upgrade()) else {
                return;
            };
            start(&workspace, &root, id, epoch);
        });
        let window = Window::new();
        window.set_title(Some("FerroUI Stage Source Comparison".into()));
        window.set_width(1040.0);
        window.set_height(620.0);
        window.set_content(Some(Control::boxed(root.clone())));
        window.show();
        if initial.is_none() {
            start(self, &root, id, epoch);
        }
        Ok(())
    }
}

fn start(workspace: &Rc<DesignerWorkspace>, root: &Ref<Control>, id: PreviewStageId, epoch: u64) {
    let status = root.get_control::<TextBlock>("StageSourceStatus");
    let reference = root.get_control::<TextBox>("StageSourceReference");
    let button = root.get_control::<Button>("CompareStageSource");
    if !button.is_enabled() {
        return;
    }
    let request = match workspace.stage_source_comparison_request(
        id,
        epoch,
        reference.text().unwrap_or_default(),
    ) {
        Ok(request) => request,
        Err(error) => {
            status.set_text(Some(&error));
            return;
        }
    };
    let model = workspace.preview_stage_model();
    let (send, receive) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new()
        .name("ferroui-stage-source".into())
        .spawn(move || {
            let _ = send.send(compare(request));
        });
    if let Err(error) = started {
        status.set_text(Some(&error.to_string()));
        return;
    }
    status.set_text(Some("Reading Git source…"));
    button.set_is_enabled(false);
    reference.set_is_enabled(false);
    let root = root.downgrade();
    let workspace = Rc::downgrade(workspace);
    let _timer = DispatcherTimer::with_callback(
        Duration::from_millis(40),
        DispatcherPriority::BACKGROUND,
        move |timer| {
            let (Some(workspace), Some(root)) = (workspace.upgrade(), root.upgrade()) else {
                timer.stop();
                return;
            };
            let result = match receive.try_recv() {
                Ok(result) => result.map_err(|error| error.to_string()),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Err("Git source comparison ended without a result".into())
                }
            };
            timer.stop();
            root.get_control::<Button>("CompareStageSource")
                .set_is_enabled(true);
            root.get_control::<TextBox>("StageSourceReference")
                .set_is_enabled(true);
            let status = root.get_control::<TextBlock>("StageSourceStatus");
            match result {
                Ok(comparison) if workspace.preview_stage_model() == model => {
                    present(&root, &comparison)
                }
                Ok(_) => {
                    status.set_text(Some("The stage or source changed. Open a new comparison."))
                }
                Err(error) => status.set_text(Some(&error)),
            }
        },
    );
}

fn present(root: &Ref<Control>, comparison: &SourceComparison) {
    let short = &comparison.commit[..8];
    let title = if comparison.previous.is_some() {
        format!("Git source · {short}")
    } else {
        format!("Added since {short}")
    };
    root.get_control::<TextBlock>("StageSourceOriginalTitle")
        .set_text(Some(&title));
    root.get_control::<TextBox>("StageSourceOriginal")
        .set_text(comparison.previous.as_deref());
    root.get_control::<TextBox>("StageSourceCurrent")
        .set_text(Some(&comparison.current));
    root.get_control::<TextBlock>("StageSourceStatus")
        .set_text(Some(&comparison.path));
}
