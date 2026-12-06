//! Read one layout sample from the app's current authored XAML frame.
use super::{FRAME_TIMEOUT, Relay, send};
use crate::{hosted_frame::FrameIdentity, layout_sample::source_revision};
use ferroui_designer::PreviewSourceAnchor;
use ferroui_designer_core::{Document, NodeKind};
use ferroui_designer_language::LineIndex;
use ferroui_designer_project::xaml_source_revision;
use ferroui_inspect::LayoutSample;
use ferroui_remote_protocol::designer::{
    DesignLayoutSampleRequest, DesignTemplateSource, MAX_DESIGN_LAYOUT_SAMPLE_BYTES,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Deserialize)]
pub(crate) struct Request {
    #[serde(flatten)]
    frame: FrameIdentity,
    anchor: PreviewSourceAnchor,
}

#[derive(Serialize)]
pub(crate) struct Report {
    revision: i64,
    sequence: i64,
    source_uri: String,
    source_revision: String,
    projected_revision: String,
    sample: LayoutSample,
}

pub(super) struct LayoutSource {
    document: Document,
    uri: String,
    address: String,
}

impl LayoutSource {
    pub(super) fn new(document: Document, uri: &str, address: &str) -> Self {
        Self {
            document,
            uri: uri.into(),
            address: address.into(),
        }
    }

    fn declaration(
        &self,
        anchor: &PreviewSourceAnchor,
    ) -> Result<(DesignTemplateSource, String), String> {
        let node = anchor.resolve(&self.document)?;
        let node = self
            .document
            .ast()
            .node(node)
            .filter(|node| node.kind == NodeKind::Element)
            .ok_or("Choose an authored XAML control")?;
        let source = self.document.valid_source();
        let position = LineIndex::new(source)
            .position(node.name_span.start)
            .map_err(|error| error.to_string())?;
        // The native XML compiler reports the first UTF-16 unit of the qualified
        // name after '<'. Its source loader strips a leading byte order mark.
        let bom = u32::from(position.line == 0 && source.starts_with('\u{feff}'));
        Ok((
            DesignTemplateSource {
                address: self.address.clone(),
                fingerprint: xaml_source_revision(&self.document) as i64,
                line: position.line as i32 + 1,
                column: (position.character - bom) as i32 + 1,
            },
            node.local_name().to_owned(),
        ))
    }
}

impl Relay {
    pub(crate) fn layout_sample(&mut self, input: Request) -> Result<Report, String> {
        let FrameIdentity { revision, sequence } = input.frame;
        let connection = self.input_connection(revision, sequence)?.clone();
        let source = self
            .layout_source
            .as_ref()
            .ok_or("Open an accepted XAML App Preview with current layout sampling support")?;
        let (declaration, type_name) = source.declaration(&input.anchor)?;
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
        let source_revision = source_revision(source.document.valid_source());
        Ok(Report {
            revision,
            sequence,
            source_uri: source.uri.clone(),
            projected_revision: source_revision.clone(),
            source_revision,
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
        let (stamp, name) = source.declaration(&parent).unwrap();
        assert_eq!(
            (stamp.line, stamp.column, name.as_str()),
            (1, 2, "StackPanel")
        );
        let (stamp, name) = source.declaration(&anchor).unwrap();
        let bytes = source.document.valid_source();
        let prefix = &bytes[..bytes.find("p:Border").unwrap()];
        assert_eq!(
            stamp.column,
            prefix.trim_start_matches('\u{feff}').encode_utf16().count() as i32 + 1
        );
        assert_eq!((stamp.line, name.as_str()), (1, "Border"));
    }
}
