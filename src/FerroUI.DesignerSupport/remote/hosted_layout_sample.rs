//! Measure one accepted source declaration in the app's native preview.
use super::previewer_windowing_platform::PreviewerWindowingPlatform;
use crate::design_window_loader::LoadedDesign;
use ferroui_base::{Ref, Visual, threading::Dispatcher, utilities::UriRef};
use ferroui_controls::Window;
use ferroui_inspect::{Inspector, LayoutSample};
use ferroui_markup_xaml::{
    XamlLoadError, diagnostics::XamlSourceInfo, source_overlay::SourceSnapshot,
    xaml_error_scope::with_xaml_errors,
};
use ferroui_remote_protocol::designer::{
    DESIGN_LAYOUT_SAMPLE_QUERY, DESIGN_LAYOUT_SAMPLE_VERSION, DESIGN_RUST_LAYOUT_SAMPLE_QUERY,
    DESIGN_RUST_LAYOUT_SAMPLE_VERSION, DesignLayoutSampleRequest, DesignLayoutSampleResult,
    MAX_DESIGN_LAYOUT_SAMPLE_BYTES,
};
use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
};
use url::Url;

#[path = "hosted_layout_sample_rust.rs"]
mod rust;

const MAX_VISUALS: usize = 8_192;

#[derive(Clone, Copy)]
enum SourceKind {
    Xaml,
    Rust,
}

#[derive(Clone)]
struct Accepted {
    revision: i64,
    sources: SourceSnapshot,
    kind: SourceKind,
}

#[derive(Default)]
pub(super) struct Availability {
    pub xaml: Option<bool>,
    pub rust: Option<bool>,
}

ferroui_base::ferro_thread_local! {
    static XAML_ENABLED: Cell<bool> = const { Cell::new(false) };
    static RUST_ENABLED: Cell<bool> = const { Cell::new(false) };
    static ACCEPTED: RefCell<Option<Accepted>> = const { RefCell::new(None) };
}

pub(super) fn configure(uri: Option<&Url>, source_snapshots: bool) {
    let requested = |key: &str, version: &str| {
        source_snapshots
            && uri.is_some_and(|uri| {
                uri.query_pairs()
                    .any(|(name, value)| name == key && value == version)
            })
    };
    XAML_ENABLED.set(requested(
        DESIGN_LAYOUT_SAMPLE_QUERY,
        DESIGN_LAYOUT_SAMPLE_VERSION,
    ));
    RUST_ENABLED.set(requested(
        DESIGN_RUST_LAYOUT_SAMPLE_QUERY,
        DESIGN_RUST_LAYOUT_SAMPLE_VERSION,
    ));
    clear();
}

pub(super) fn xaml_enabled() -> bool {
    XAML_ENABLED.get()
}

pub(super) fn clear() {
    ACCEPTED.with(|accepted| *accepted.borrow_mut() = None);
}

pub(super) fn accept(
    revision: Option<i64>,
    design: &LoadedDesign,
    sources: Option<&SourceSnapshot>,
) -> Availability {
    let Some((revision, sources)) = revision.zip(sources) else {
        return Availability::default();
    };
    let kind = match design.rust_fixture {
        true if RUST_ENABLED.get() && rust::has_compiled_source(&design.root, MAX_VISUALS) => {
            SourceKind::Rust
        }
        false if xaml_enabled() => SourceKind::Xaml,
        _ => return Availability::default(),
    };
    let accepted = Accepted {
        revision,
        sources: sources.clone(),
        kind,
    };
    ACCEPTED.with(|slot| *slot.borrow_mut() = Some(accepted));
    Availability {
        xaml: matches!(kind, SourceKind::Xaml).then_some(true),
        rust: matches!(kind, SourceKind::Rust).then_some(true),
    }
}

pub(super) fn deliver(
    request: &DesignLayoutSampleRequest,
    window: Option<Ref<Window>>,
) -> DesignLayoutSampleResult {
    let mut reply = DesignLayoutSampleResult {
        revision: request.revision,
        sequence: request.sequence,
        request: request.request,
        ..Default::default()
    };
    match sample(request, window).and_then(|sample| {
        let payload = serde_json::to_string(&sample).map_err(|error| error.to_string())?;
        if payload.len() > MAX_DESIGN_LAYOUT_SAMPLE_BYTES {
            return Err("The application layout sample exceeds the preview limit".into());
        }
        Ok(payload)
    }) {
        Ok(payload) => reply.sample = Some(payload),
        Err(error) => reply.error = Some(error),
    }
    reply
}

fn sample(
    request: &DesignLayoutSampleRequest,
    window: Option<Ref<Window>>,
) -> Result<LayoutSample, String> {
    // The announced sequence fences preview replacements. The measurement reads
    // the currently settled layout on the UI thread.
    let current_frame = || {
        PreviewerWindowingPlatform::announced_frame() == Some((request.revision, request.sequence))
    };
    let accepted = ACCEPTED
        .with(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|accepted| accepted.revision == request.revision)
                .cloned()
        })
        .filter(|_| current_frame())
        .ok_or("The hosted layout frame changed. Wait for the current preview.")?;
    let root = window
        .filter(|window| window.platform_impl().is_some())
        .ok_or("The application preview window retired")?
        .upcast::<Visual>();
    let target = Target::from_request(accepted.kind, request)?;
    let result = catch_unwind(AssertUnwindSafe(|| {
        accepted.sources.run(|| {
            Dispatcher::ui_thread().capture_unhandled_exceptions(|| {
                with_xaml_errors(|| {
                    let visual = resolve_visual(&root, &target, request)
                        .map_err(XamlLoadError::with_message)?;
                    Inspector::layout_sample(&visual, &root).map_err(XamlLoadError::with_message)
                })
                .map_err(|error| error.to_string())
            })
        })?
    }))
    .map_err(|_| "The application could not sample its native layout")??;
    if !current_frame() {
        return Err("The hosted layout frame changed while it was sampled".into());
    }
    Ok(result)
}

enum Target {
    Xaml(Url),
    Rust(rust::Target),
}

impl Target {
    fn from_request(kind: SourceKind, request: &DesignLayoutSampleRequest) -> Result<Self, String> {
        let target = &request.source;
        if target.address.len() > 4096
            || target.line < 1
            || target.column < 1
            || request.type_name.is_empty()
            || request.type_name.len() > 512
        {
            return Err("Choose one authored control from the current preview".into());
        }
        match (kind, &request.rust) {
            (SourceKind::Xaml, None) => UriRef::parse_absolute(&target.address)
                .ok()
                .filter(|address| address.scheme() == "ferres" && address.host_str().is_some())
                .map(Self::Xaml)
                .ok_or_else(|| "The selected element has no packaged loader address".into()),
            (SourceKind::Rust, Some(invocation)) => {
                rust::Target::new(target, invocation).map(Self::Rust)
            }
            _ => Err(
                "The hosted layout declaration does not match the accepted preview source kind"
                    .into(),
            ),
        }
    }

    fn matches(&self, visual: &Visual, request: &DesignLayoutSampleRequest) -> bool {
        match self {
            Self::Xaml(address) => XamlSourceInfo::for_object(visual).is_some_and(|info| {
                let target = &request.source;
                info.loader_uri() == Some(address.as_str())
                    && info.source_revision() == Some(target.fingerprint as u64)
                    && info.line_number() == target.line
                    && info.line_position() == target.column
            }),
            Self::Rust(target) => target.matches(visual),
        }
    }

    fn declaration(&self) -> &'static str {
        match self {
            Self::Xaml(_) => "XAML declaration",
            Self::Rust(_) => "compiled Rust declaration",
        }
    }
}

fn resolve_visual(
    root: &Ref<Visual>,
    target: &Target,
    request: &DesignLayoutSampleRequest,
) -> Result<Ref<Visual>, String> {
    let mut found = None;
    for (index, visual) in root.get_self_and_visual_descendants().enumerate() {
        if index == MAX_VISUALS {
            return Err(
                "The application layout is too large to prove a unique source match".into(),
            );
        }
        if visual.get_type().name() != request.type_name || !target.matches(&visual, request) {
            continue;
        }
        if found.replace(visual).is_some() {
            return Err(format!(
                "Multiple app visuals came from this {}",
                target.declaration()
            ));
        }
    }
    found.ok_or_else(|| {
        format!(
            "This {} has no native visual in the app preview",
            target.declaration()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_controls::{
        Border, Control, StackPanel,
        testing::{TestServices, UnitTestApplication},
    };
    use ferroui_remote_protocol::designer::DesignTemplateSource;

    #[test]
    fn authored_layout_sample_matches_exact_stamp_and_refuses_duplicate_native_instances() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let address = "ferres://designer/Sample.xaml";
        let stamp = |fingerprint| {
            let control = Border::new();
            XamlSourceInfo::set_xaml_source_info(
                &Control::boxed(control.clone()),
                Some(
                    XamlSourceInfo::new(17, 26, None)
                        .with_loader_uri(address)
                        .with_source_revision(fingerprint),
                ),
            );
            control
        };
        let panel = StackPanel::new();
        let target = stamp(29);
        panel.children().add(stamp(28));
        panel.children().add(target.clone());
        let window = Window::new();
        window.set_width(300.0);
        window.set_height(200.0);
        window.set_content(Some(Control::boxed(panel.clone())));
        window.show();
        window.update_layout();
        let root = window.clone().upcast::<Visual>();
        let mut request = DesignLayoutSampleRequest {
            type_name: "Border".into(),
            source: DesignTemplateSource {
                address: address.into(),
                fingerprint: 29,
                line: 17,
                column: 26,
            },
            ..Default::default()
        };
        let source = Target::from_request(SourceKind::Xaml, &request).unwrap();
        assert!(resolve_visual(&root, &source, &request).unwrap() == target.upcast::<Visual>());
        request.source.column -= 1;
        assert!(
            resolve_visual(&root, &source, &request)
                .unwrap_err()
                .contains("no native visual")
        );
        request.source.column += 1;
        panel.children().add(stamp(29));
        window.update_layout();
        assert!(
            resolve_visual(&root, &source, &request)
                .unwrap_err()
                .contains("Multiple app visuals")
        );
        window.close();
    }
}
