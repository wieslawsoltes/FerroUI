//! Read one layout sample from the application's current accepted authored frame.
mod rust;

use super::{FRAME_TIMEOUT, Relay, send};
use crate::{hosted_frame::FrameIdentity, layout_sample::source_revision};
use ferroui_designer::PreviewSourceAnchor;
use ferroui_designer_core::{Document, NodeKind};
use ferroui_designer_language::{LineIndex, Range};
use ferroui_designer_project::xaml_source_revision;
use ferroui_inspect::LayoutSample;
use ferroui_remote_protocol::designer::{
    DesignLayoutRustSource, DesignLayoutSampleRequest, DesignTemplateSource,
    MAX_DESIGN_LAYOUT_SAMPLE_BYTES,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Deserialize)]
pub(crate) struct Request {
    #[serde(flatten)]
    frame: FrameIdentity,
    anchor: PreviewSourceAnchor,
    active_block: Option<Range>,
}

#[derive(Serialize)]
pub(crate) struct Report {
    revision: i64,
    sequence: i64,
    source_uri: String,
    source_revision: String,
    projected_revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_block: Option<Range>,
    sample: LayoutSample,
}

pub(super) struct LayoutSource {
    document: Document,
    uri: String,
    declarations: Declarations,
}

enum Declarations {
    Xaml(String),
    Rust(Box<rust::Declarations>),
}

struct Declaration {
    source: DesignTemplateSource,
    type_name: String,
    rust: Option<DesignLayoutRustSource>,
}

impl LayoutSource {
    pub(super) fn new(document: Document, uri: &str, address: &str) -> Self {
        Self {
            document,
            uri: uri.into(),
            declarations: Declarations::Xaml(address.into()),
        }
    }

    pub(super) fn for_rust(
        document: &crate::document::DesignDocument<'_>,
        uri: &str,
    ) -> Option<Self> {
        let declarations = rust::Declarations::capture(document)?;
        Some(Self {
            document: document.xaml.clone(),
            uri: uri.to_owned(),
            declarations: Declarations::Rust(Box::new(declarations)),
        })
    }

    fn active_block(&self) -> Option<&Range> {
        match &self.declarations {
            Declarations::Xaml(_) => None,
            Declarations::Rust(rust) => Some(&rust.active_block),
        }
    }

    fn declaration(&self, anchor: &PreviewSourceAnchor) -> Result<Declaration, String> {
        let id = anchor.resolve(&self.document)?;
        let node = self
            .document
            .ast()
            .node(id)
            .filter(|node| node.kind == NodeKind::Element)
            .ok_or("Choose an authored control")?;
        let type_name = node.local_name().to_owned();
        let (source, rust) = match &self.declarations {
            Declarations::Xaml(address) => {
                (self.xaml_declaration(node.name_span.start, address)?, None)
            }
            Declarations::Rust(rust) => (
                rust.declaration(id, &self.uri)?,
                Some(rust.invocation.clone()),
            ),
        };
        Ok(Declaration {
            source,
            type_name,
            rust,
        })
    }

    fn source_revision(&self, projected: &str) -> String {
        match &self.declarations {
            Declarations::Xaml(_) => projected.to_owned(),
            Declarations::Rust(rust) => rust.source_revision.clone(),
        }
    }

    fn xaml_declaration(
        &self,
        name_start: usize,
        address: &str,
    ) -> Result<DesignTemplateSource, String> {
        let source = self.document.valid_source();
        let position = LineIndex::new(source)
            .position(name_start)
            .map_err(|error| error.to_string())?;
        // The native XML compiler reports the first UTF-16 unit of the qualified
        // name after '<'. Its source loader strips a leading byte order mark.
        let bom = u32::from(position.line == 0 && source.starts_with('\u{feff}'));
        Ok(DesignTemplateSource {
            address: address.to_owned(),
            fingerprint: xaml_source_revision(&self.document) as i64,
            line: position.line as i32 + 1,
            column: (position.character - bom) as i32 + 1,
        })
    }
}

impl Relay {
    pub(crate) fn layout_sample(&mut self, input: Request) -> Result<Report, String> {
        let FrameIdentity { revision, sequence } = input.frame;
        let connection = self.input_connection(revision, sequence)?.clone();
        let source = self
            .layout_source
            .as_ref()
            .ok_or("Open an accepted App Preview with current layout sampling support")?;
        if input
            .active_block
            .as_ref()
            .is_some_and(|expected| source.active_block() != Some(expected))
        {
            return Err("Choose an App Preview of the same RSX invocation".into());
        }
        let Declaration {
            source: declaration,
            type_name,
            rust,
        } = source.declaration(&input.anchor)?;
        self.next_layout += 1;
        let request = self.next_layout;
        let (pending, changed) = &*self.events;
        let newer_frame = |state: &super::Events| {
            state
                .latest
                .as_ref()
                .is_some_and(|frame| frame.frame.sequence_id != sequence)
        };
        {
            let mut state = pending.lock().unwrap();
            if newer_frame(&state) {
                return Err("The hosted frame changed. Wait for the current frame.".into());
            }
            state.layout_request = Some((request, sequence));
            state.layout_result = None;
        }
        let sent = send(
            &connection,
            Arc::new(DesignLayoutSampleRequest {
                revision,
                sequence,
                request,
                source: declaration,
                type_name,
                rust,
            }),
        );
        let mut state = pending.lock().unwrap();
        if sent.is_ok() {
            (state, _) = changed
                .wait_timeout_while(state, FRAME_TIMEOUT, |state| {
                    !state.disconnected && !newer_frame(state) && state.layout_result.is_none()
                })
                .unwrap();
        }
        state.layout_request = None;
        sent?;
        if state.disconnected || newer_frame(&state) {
            return Err("The hosted frame changed while it was sampled".into());
        }
        let answer = state
            .layout_result
            .take()
            .ok_or("The application did not provide a layout sample")?;
        drop(state);
        if let Some(error) = answer.error {
            return Err(error);
        }
        let payload = answer
            .sample
            .as_deref()
            .filter(|sample| sample.len() <= MAX_DESIGN_LAYOUT_SAMPLE_BYTES)
            .ok_or("The application sent an incomplete or oversized layout sample")?;
        let sample = serde_json::from_str(payload).map_err(|error| error.to_string())?;
        let projected_revision = source_revision(source.document.valid_source());
        Ok(Report {
            revision,
            sequence,
            source_uri: source.uri.clone(),
            source_revision: source.source_revision(&projected_revision),
            projected_revision,
            active_block: source.active_block().cloned(),
            sample,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_declaration_uses_exact_qualified_name_position_after_bom_and_utf16() {
        let source = "\u{feff}<p:StackPanel xmlns:p=\"https://github.com/ferroui\"><!-- 🙂 --><p:Border Name=\"Card\"/></p:StackPanel>";
        let document = Document::new(source).unwrap();
        let root = document.ast().root();
        let child = document
            .ast()
            .nodes_in_source_order()
            .find(|node| node.local_name() == "Border")
            .unwrap()
            .id;
        let parent = PreviewSourceAnchor::capture(&document, root).unwrap();
        let anchor = PreviewSourceAnchor::capture(&document, child).unwrap();
        let source =
            LayoutSource::new(document, "file:///Sample.xaml", "ferres://demo/Sample.xaml");
        let Declaration {
            source: stamp,
            type_name: name,
            ..
        } = source.declaration(&parent).unwrap();
        assert_eq!(
            (stamp.line, stamp.column, name.as_str()),
            (1, 2, "StackPanel")
        );
        let Declaration {
            source: stamp,
            type_name: name,
            ..
        } = source.declaration(&anchor).unwrap();
        let bytes = source.document.valid_source();
        let prefix = &bytes[..bytes.find("p:Border").unwrap()];
        assert_eq!(
            stamp.column,
            prefix.trim_start_matches('\u{feff}').encode_utf16().count() as i32 + 1
        );
        assert_eq!((stamp.line, name.as_str()), (1, "Border"));
    }
}
