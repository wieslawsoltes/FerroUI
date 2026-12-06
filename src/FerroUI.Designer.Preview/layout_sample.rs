use crate::renderer::Renderer;
use base64::{Engine, engine::general_purpose::STANDARD};
use ferroui_designer::PreviewSourceAnchor;
use ferroui_designer_core::NodeId;
use ferroui_designer_language::Range;
use ferroui_inspect::LayoutSample;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
pub(crate) struct Request {
    frame: u64,
    node: NodeId,
}

#[derive(Serialize)]
pub(crate) struct Report {
    frame: u64,
    node: NodeId,
    anchor: PreviewSourceAnchor,
    source_uri: String,
    source_revision: String,
    projected_revision: String,
    active_block: Option<Range>,
    sample: LayoutSample,
}

impl Renderer {
    pub(crate) fn layout_sample(&self, request: Request) -> Result<Report, String> {
        let stage = self.stage(request.frame)?;
        let session = stage.session.borrow();
        let document = session.document();
        let projected = document.valid_source();
        let authored = stage.authored_rsx.as_ref();
        let source = authored.map_or(projected, |rust| rust.source());
        Ok(Report {
            frame: request.frame,
            node: request.node,
            anchor: PreviewSourceAnchor::capture(document, request.node)?,
            source_uri: session.document_uri().into(),
            source_revision: source_revision(source),
            projected_revision: source_revision(projected),
            active_block: authored.map(|rust| rust.active_range().clone()),
            sample: stage.sources.run(|| session.layout_sample(request.node))?,
        })
    }
}

pub(crate) fn source_revision(source: &str) -> String {
    STANDARD.encode(Sha256::digest(source.as_bytes()))
}
