use crate::{PreparedReload, ReloadError};
use ferroui_base::{BoxedValue, FerroObject, Ref};
use ferroui_markup_xaml::diagnostics::XamlSourceInfo;
use std::rc::Rc;

/// Prepare the source stamp of a root whose native identity survives the reload.
pub(crate) fn prepare_root(
    root: Ref<FerroObject>,
    candidate: &FerroObject,
) -> Option<Box<dyn PreparedReload>> {
    let after = XamlSourceInfo::for_object(candidate)?;
    after.source_uri()?;
    let before = XamlSourceInfo::for_object(&root);
    if before.as_ref().is_some_and(|before| {
        before
            .source_uri()
            .is_some_and(|uri| Some(uri) != after.source_uri())
            || before
                .loader_uri()
                .is_some_and(|uri| Some(uri) != after.loader_uri())
    }) {
        return None;
    }
    Some(Box::new(RootSourceChange {
        root: Rc::new(root),
        before,
        after,
        applied: false,
    }))
}

struct RootSourceChange {
    root: BoxedValue,
    before: Option<XamlSourceInfo>,
    after: XamlSourceInfo,
    applied: bool,
}

impl PreparedReload for RootSourceChange {
    fn commit(&mut self) -> Result<(), ReloadError> {
        self.applied = true;
        XamlSourceInfo::set_xaml_source_info(&self.root, Some(self.after.clone()));
        Ok(())
    }

    fn rollback(&mut self) {
        if self.applied {
            XamlSourceInfo::set_xaml_source_info(&self.root, self.before.clone());
        }
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;
    use crate::{ComponentReloadTarget, ReloadManifest, ReloadStatus, ReloadTarget};
    use ferroui_controls::{
        ContentControl, TextBlock,
        testing::{TestServices, UnitTestApplication},
    };
    use ferroui_markup_xaml::FromXamlObject;

    #[test]
    fn packaged_component_stamps_original_markup_and_rolls_back_source_with_content() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        ferroui_controls::register_types();
        ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();
        let uri = "ferres://reload.source/Views/Review.xaml";
        let file = std::env::temp_dir().join("Reload #1.xaml");
        let document = "\u{feff}<ContentControl xmlns='https://github.com/ferroui'\r\n xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' x:Class='Example.𐐀Review'><TextBlock Name='Summary' Width='120'/></ContentControl>";
        let manifest = ReloadManifest::parse(&serde_json::json!({
            "version": 1, "documents": [{ "uri": uri, "source_path": file, "source": document }],
        }).to_string()).unwrap();
        let mut configuration = manifest.configuration(None);
        configuration.set_create_source_info(true);
        let root = ContentControl::new();
        let target: Rc<dyn ReloadTarget> = Rc::new(ComponentReloadTarget::content_control(
            &root,
            uri.into(),
            document.into(),
            configuration,
        ));
        let mut session = manifest.session().unwrap();
        session.register_target(&target);

        let source_uri = url::Url::from_file_path(file).unwrap();
        let assert_layout_source = |source: &str, width: f64| {
            let child = Ref::<TextBlock>::from_xaml_object(&root.content().unwrap()).unwrap();
            let stamp = XamlSourceInfo::for_object(&child).unwrap();
            let line = source.lines().nth(1).unwrap();
            let column = line
                .split_once("TextBlock")
                .unwrap()
                .0
                .encode_utf16()
                .count() as i32
                + 1;
            let revision = ferroui_reload_protocol::fingerprint(
                source.trim_start_matches('\u{feff}').as_bytes(),
            );
            assert_eq!(child.width(), width);
            assert_eq!(stamp.source_uri(), Some(&source_uri));
            assert_eq!(stamp.loader_uri(), Some(uri));
            assert_eq!(stamp.source_revision(), Some(revision));
            assert_eq!((stamp.line_number(), stamp.line_position()), (2, column));
            assert_eq!(
                XamlSourceInfo::for_object(&root).unwrap().source_revision(),
                Some(revision)
            );
        };
        session.submit(uri.into(), document.into());
        assert_eq!(
            session.apply_pending().unwrap().status,
            ReloadStatus::Applied
        );
        assert_layout_source(document, 120.0);

        let updated = document.replace("Width='120'", "Width='168'");
        session.submit(uri.into(), updated.clone());
        assert_eq!(
            session.apply_pending().unwrap().status,
            ReloadStatus::Applied
        );
        assert_layout_source(&updated, 168.0);

        session.submit(uri.into(), updated.replace("Width='168'", "Width='190'"));
        let rejected = session
            .apply_pending_with(|| Err(ReloadError::Failed("late rejection".into())))
            .unwrap();
        assert_eq!(rejected.status, ReloadStatus::Failed);
        assert_layout_source(&updated, 168.0);
    }
}
