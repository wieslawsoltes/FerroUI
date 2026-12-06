//! Compare one accepted XAML declaration against its actual app layout.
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
    DESIGN_LAYOUT_SAMPLE_QUERY, DESIGN_LAYOUT_SAMPLE_VERSION, DesignLayoutSampleRequest,
    DesignLayoutSampleResult, MAX_DESIGN_LAYOUT_SAMPLE_BYTES,
};
use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
};
use url::Url;

const MAX_VISUALS: usize = 8_192;

ferroui_base::ferro_thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ACCEPTED: RefCell<Option<(i64, SourceSnapshot)>> = const { RefCell::new(None) };
}

pub(super) fn configure(uri: Option<&Url>, source_snapshots: bool) {
    ENABLED.set(
        source_snapshots
            && uri.is_some_and(|uri| {
                uri.query_pairs().any(|(name, version)| {
                    name == DESIGN_LAYOUT_SAMPLE_QUERY && version == DESIGN_LAYOUT_SAMPLE_VERSION
                })
            }),
    );
    clear();
}

pub(super) fn enabled() -> bool {
    ENABLED.get()
}

pub(super) fn clear() {
    ACCEPTED.with(|accepted| *accepted.borrow_mut() = None);
}

pub(super) fn accept(
    revision: Option<i64>,
    design: &LoadedDesign,
    sources: Option<&SourceSnapshot>,
) -> Option<bool> {
    if !enabled() || design.rust_fixture {
        return None;
    }
    let accepted = (revision?, sources?.clone());
    ACCEPTED.with(|slot| *slot.borrow_mut() = Some(accepted));
    Some(true)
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
    let sources = ACCEPTED
        .with(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|(revision, _)| *revision == request.revision)
                .map(|(_, sources)| sources.clone())
        })
        .filter(|_| current_frame())
        .ok_or("The hosted layout frame changed. Wait for the current preview.")?;
    let root = window
        .filter(|window| window.platform_impl().is_some())
        .ok_or("The application preview window retired")?
        .upcast::<Visual>();
    let address = target_address(request)?;
    let result = catch_unwind(AssertUnwindSafe(|| {
        sources.run(|| {
            Dispatcher::ui_thread().capture_unhandled_exceptions(|| {
                with_xaml_errors(|| {
                    let visual = resolve_visual(&root, &address, request)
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

fn target_address(request: &DesignLayoutSampleRequest) -> Result<Url, String> {
    let target = &request.source;
    if target.address.len() > 4096
        || target.line < 1
        || target.column < 1
        || request.type_name.is_empty()
        || request.type_name.len() > 512
    {
        return Err("Choose one authored XAML element from the current preview".into());
    }
    UriRef::parse_absolute(&target.address)
        .ok()
        .filter(|address| address.scheme() == "ferres" && address.host_str().is_some())
        .ok_or_else(|| "The selected element has no packaged loader address".into())
}

fn resolve_visual(
    root: &Ref<Visual>,
    address: &Url,
    request: &DesignLayoutSampleRequest,
) -> Result<Ref<Visual>, String> {
    let target = &request.source;
    let mut found = None;
    for (index, visual) in root.get_self_and_visual_descendants().enumerate() {
        if index == MAX_VISUALS {
            return Err(
                "The application layout is too large to prove a unique source match".into(),
            );
        }
        if visual.get_type().name() != request.type_name {
            continue;
        }
        let Some(info) = XamlSourceInfo::for_object(&visual) else {
            continue;
        };
        if info.loader_uri() != Some(address.as_str())
            || info.source_revision() != Some(target.fingerprint as u64)
            || info.line_number() != target.line
            || info.line_position() != target.column
        {
            continue;
        }
        if found.replace(visual).is_some() {
            return Err("Multiple app visuals came from this XAML declaration".into());
        }
    }
    found.ok_or_else(|| "This XAML declaration has no native visual in the app preview".into())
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
        let address = target_address(&request).unwrap();
        assert!(resolve_visual(&root, &address, &request).unwrap() == target.upcast::<Visual>());
        request.source.column -= 1;
        assert!(
            resolve_visual(&root, &address, &request)
                .unwrap_err()
                .contains("no native visual")
        );
        request.source.column += 1;
        panel.children().add(stamp(29));
        window.update_layout();
        assert!(
            resolve_visual(&root, &address, &request)
                .unwrap_err()
                .contains("Multiple app visuals")
        );
        window.close();
    }
}
