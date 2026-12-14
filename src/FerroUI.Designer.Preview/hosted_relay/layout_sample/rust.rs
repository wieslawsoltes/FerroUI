use crate::{document::DesignDocument, layout_sample::source_revision};
use ferroui_designer_core::NodeId;
use ferroui_designer_language::{LineIndex, Position, Range};
use ferroui_remote_protocol::designer::{DesignLayoutRustSource, DesignTemplateSource};
use std::collections::BTreeMap;

pub(super) struct Declarations {
    pub(super) active_block: Range,
    pub(super) invocation: DesignLayoutRustSource,
    pub(super) source_revision: String,
    fingerprint: i64,
    index: LineIndex,
    elements: BTreeMap<NodeId, usize>,
}

impl Declarations {
    pub(super) fn capture(document: &DesignDocument<'_>) -> Option<Self> {
        let projection = document.rsx.as_ref()?;
        let source = document.source;
        let index = document.index.clone();
        let (invocation_line, invocation_column) =
            rust_position(&index, projection.invocation_call_start()).ok()?;
        let elements: BTreeMap<_, _> = document
            .xaml
            .ast()
            .nodes_in_source_order()
            .filter_map(|node| Some((node.id, document.rsx_node(node.id)?.1.name.start)))
            .collect();
        if elements.is_empty() {
            return None;
        }
        Some(Self {
            active_block: document.range(projection.invocation).ok()?,
            invocation: DesignLayoutRustSource {
                invocation_line,
                invocation_column,
            },
            source_revision: source_revision(source),
            fingerprint: ferroui_reload_protocol::fingerprint(source.as_bytes()) as i64,
            index,
            elements,
        })
    }

    pub(super) fn declaration(
        &self,
        id: NodeId,
        uri: &str,
    ) -> Result<DesignTemplateSource, String> {
        let offset = *self
            .elements
            .get(&id)
            .ok_or("Choose a control with a mapped Rust declaration")?;
        let (line, column) = rust_position(&self.index, offset)?;
        Ok(DesignTemplateSource {
            address: uri.to_owned(),
            fingerprint: self.fingerprint,
            line,
            column,
        })
    }
}

fn rust_position(index: &LineIndex, offset: usize) -> Result<(i32, i32), String> {
    let position = index.position(offset).map_err(|error| error.to_string())?;
    let start = index
        .offset(Position {
            line: position.line,
            character: 0,
        })
        .map_err(|error| error.to_string())?;
    // Rust compiler spans use one-based Unicode scalar columns. The UTF-16
    // editor range is only needed to identify the invocation in VS Code.
    let prefix = &index.source()[start..offset];
    let prefix = if position.line == 0 {
        prefix.strip_prefix('\u{feff}').unwrap_or(prefix)
    } else {
        prefix
    };
    Ok((position.line as i32 + 1, prefix.chars().count() as i32 + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Language, Source};

    #[test]
    fn compiler_columns_skip_the_first_line_bom() {
        let source = "\u{feff}/*🙂*/ Border";
        let offset = source.find("Border").unwrap();
        let position = rust_position(&LineIndex::new(source), offset).unwrap();
        assert_eq!(position, (1, 7));
        assert_eq!(
            ferroui_designer_project::rust_source_offset(
                source,
                position.0 as u32,
                position.1 as u32
            ),
            Some(offset),
        );
    }

    #[test]
    fn stamps_selected_qualified_rsx_path_and_mapped_element_after_unicode() {
        let line = "fn current() { return /*🙂*/ ::ferroui_view::rsx! { StackPanel { /*🙂*/ Border {} } }; }";
        let rust =
            format!("fn earlier() {{ rsx! {{ StackPanel {{ Border {{}} }} }}; }}\r\n{line}\r\n");
        let uri = "file:///Sample.rs";
        let input = Source {
            uri: uri.into(),
            source: rust.clone(),
            language: Language::Rust,
            caret: Position {
                line: 1,
                character: line
                    .split_once("StackPanel")
                    .unwrap()
                    .0
                    .encode_utf16()
                    .count() as u32,
            },
            project: None,
        };
        let design = DesignDocument::parse(&input, None).unwrap();
        let declarations = Declarations::capture(&design).unwrap();
        let border = design
            .xaml
            .ast()
            .nodes_in_source_order()
            .find(|node| node.local_name() == "Border")
            .unwrap();
        let stamp = declarations.declaration(border.id, uri).unwrap();
        let column = |needle| line.split_once(needle).unwrap().0.chars().count() as i32 + 1;
        assert_eq!(declarations.active_block.start.line, 1);
        assert_eq!(declarations.invocation.invocation_line, 2);
        assert_eq!(
            declarations.invocation.invocation_column,
            column("::ferroui_view")
        );
        assert_eq!((stamp.line, stamp.column), (2, column("Border")));
        assert_eq!(
            stamp.fingerprint as u64,
            ferroui_reload_protocol::fingerprint(rust.as_bytes())
        );
        assert_eq!(declarations.source_revision, source_revision(&rust));
    }
}
