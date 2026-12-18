//! Resolve the selected native Rust control's accepted source provenance.
use ferroui_base::{Visual, diagnostics::RsxSourceInfo, utilities::UriRef};
use ferroui_remote_protocol::designer::{DesignLayoutRustSource, DesignTemplateSource};
use std::path::PathBuf;
use url::Url;

pub(super) fn has_compiled_source(root: &Visual, limit: usize) -> bool {
    root.get_self_and_visual_descendants()
        .take(limit)
        .any(|visual| {
            RsxSourceInfo::get(&visual).is_some_and(|info| info.compiled.revision.is_some())
        })
}

pub(super) struct Target {
    path: PathBuf,
    revision: u64,
    element: (usize, usize),
    invocation: (usize, usize),
}

impl Target {
    pub(super) fn new(
        source: &DesignTemplateSource,
        invocation: &DesignLayoutRustSource,
    ) -> Result<Self, String> {
        if invocation.invocation_line < 1 || invocation.invocation_column < 1 {
            return Err("Choose the compiled RSX invocation from the current preview".into());
        }
        let address = UriRef::parse_absolute(&source.address)
            .map_err(|_| "The compiled Rust declaration has no valid file URI")?;
        let path =
            canonical_path(&address).ok_or("The compiled Rust source file is unavailable")?;
        Ok(Self {
            path,
            revision: source.fingerprint as u64,
            element: (source.line as usize, source.column as usize),
            invocation: (
                invocation.invocation_line as usize,
                invocation.invocation_column as usize,
            ),
        })
    }

    pub(super) fn matches(&self, visual: &Visual) -> bool {
        let Some(info) = RsxSourceInfo::get(visual) else {
            return false;
        };
        // View's resolver checks the compiled predecessor before publishing
        // a remapped position. If no accepted remap exists it returns compiled.
        let current = info.location();
        info.compiled.revision.is_some()
            && current.revision == Some(self.revision)
            && current.element == self.element
            && current.invocation == self.invocation
            && info
                .source_uri()
                .and_then(|uri| canonical_path(&uri))
                .is_some_and(|path| path == self.path)
    }
}

fn canonical_path(uri: &Url) -> Option<PathBuf> {
    if uri.scheme() != "file" || uri.query().is_some() || uri.fragment().is_some() {
        return None;
    }
    uri.to_file_path().ok()?.canonicalize().ok()
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;
    use crate::remote::hosted_layout_sample::{SourceKind, Target as LayoutTarget, resolve_visual};
    use ferroui_base::diagnostics::RsxSourceLocation;
    use ferroui_controls::{
        Border, StackPanel,
        testing::{TestServices, UnitTestApplication},
    };
    use ferroui_remote_protocol::designer::DesignLayoutSampleRequest;

    #[test]
    fn compiled_rust_layout_match_requires_current_file_invocation_element_and_unique_instance() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let compiled = RsxSourceLocation {
            revision: Some(49),
            invocation: (5, 3),
            element: (8, 24),
            index: 4,
        };
        let info = RsxSourceInfo::new(file!(), env!("CARGO_MANIFEST_DIR"), compiled);
        let add = |panel: &StackPanel, info: RsxSourceInfo| {
            let control = Border::new();
            control.set_value(RsxSourceInfo::location_property(), Some(info));
            panel.children().add(control.clone());
            control.upcast::<Visual>()
        };
        let panel = StackPanel::new();
        assert!(!has_compiled_source(&panel, 8));
        let remapped = add(
            &panel,
            info.with_resolver(|info| RsxSourceLocation {
                revision: Some(50),
                invocation: (6, 3),
                element: (9, 24),
                ..info.compiled
            }),
        );
        assert!(has_compiled_source(&panel, 8));
        let root = panel.clone().upcast::<Visual>();
        let mut request = DesignLayoutSampleRequest {
            type_name: "Border".into(),
            source: DesignTemplateSource {
                address: info.source_uri().unwrap().into(),
                fingerprint: 49,
                line: 8,
                column: 24,
            },
            rust: Some(DesignLayoutRustSource {
                invocation_line: 5,
                invocation_column: 3,
            }),
            ..Default::default()
        };
        let find = |request: &DesignLayoutSampleRequest| {
            let target = LayoutTarget::from_request(SourceKind::Rust, request)?;
            resolve_visual(&root, &target, request)
        };
        assert!(find(&request).unwrap_err().contains("no native visual"));
        let mut current = request.clone();
        current.source.fingerprint = 50;
        current.source.line = 9;
        current.rust.as_mut().unwrap().invocation_line = 6;
        assert_eq!(find(&current).unwrap(), remapped);

        let selected = add(&panel, info);
        assert_eq!(find(&request).unwrap(), selected);
        assert!(LayoutTarget::from_request(SourceKind::Xaml, &request).is_err());
        let mut different_file = request.clone();
        different_file.source.address =
            Url::from_file_path(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
                .unwrap()
                .into();
        assert!(
            find(&different_file)
                .unwrap_err()
                .contains("no native visual")
        );
        request.rust.as_mut().unwrap().invocation_column += 1;
        assert!(find(&request).unwrap_err().contains("no native visual"));
        request.rust.as_mut().unwrap().invocation_column -= 1;
        request.source.fingerprint += 1;
        assert!(find(&request).unwrap_err().contains("no native visual"));
        request.source.fingerprint -= 1;
        add(&panel, info);
        assert!(find(&request).unwrap_err().contains("Multiple app visuals"));
    }
}
