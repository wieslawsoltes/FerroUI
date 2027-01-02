//! Files inside a document whose text belongs to it (`w:altChunk`), as programs write them that put
//! documents together. Their text takes their place when the document is read, as in Word, and is
//! written as a part of the document.

use super::fragment::{Fragment, PasteMode};
use super::Editor;
use crate::content::*;
use crate::{docx, html, rtf, Document};
use ferroui_openxml::{Element, Ns, Package};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Files in files. One that has itself inside would never end.
const MAX_DEPTH: usize = 6;

fn is_chunk(other: &Other) -> bool {
    other.element.is(Ns::W, "altChunk")
}

/// The files in a story, in their order.
fn chunks_in(blocks: &[Arc<Block>], out: &mut Vec<Arc<Element>>) {
    for block in blocks {
        match &**block {
            Block::Other(other) if is_chunk(other) => out.push(Arc::clone(&other.element)),
            Block::Table(table) => {
                let cells = table.rows.iter().flat_map(|row| &row.cells);
                cells.for_each(|cell| chunks_in(&cell.blocks, out));
            }
            _ => {}
        }
    }
}

/// The text of a file, by its identity.
type Texts = FxHashMap<*const Element, Vec<Arc<Block>>>;

/// The blocks with the text of the files in their places.
fn with_texts(blocks: &[Arc<Block>], texts: &Texts) -> Vec<Arc<Block>> {
    let mut all = Vec::with_capacity(blocks.len());
    for block in blocks {
        match &**block {
            Block::Other(other) if is_chunk(other) => {
                let Some(text) = texts.get(&Arc::as_ptr(&other.element)) else {
                    all.push(Arc::clone(block));
                    continue;
                };
                all.extend(text.iter().map(|block| match &other.wrap {
                    Some(wrap) => wrapped(block, wrap),
                    None => Arc::clone(block),
                }));
            }
            Block::Table(table) => {
                let mut table = table.clone();
                for row in &mut table.rows {
                    for cell in &mut Arc::make_mut(row).cells {
                        let mut found = Vec::new();
                        chunks_in(&cell.blocks, &mut found);
                        if !found.is_empty() {
                            let blocks = with_texts(&cell.blocks, texts);
                            Arc::make_mut(cell).blocks = blocks;
                        }
                    }
                }
                all.push(Arc::new(Block::Table(table)));
            }
            _ => all.push(Arc::clone(block)),
        }
    }
    all
}

/// A block inside of what was around the file.
fn wrapped(block: &Arc<Block>, around: &Arc<Wrap>) -> Arc<Block> {
    let place = |wrap: &mut Option<Arc<Wrap>>| {
        let own: Vec<Arc<Wrap>> = Wrap::chain(wrap.as_ref()).cloned().collect();
        let mut whole = Arc::clone(around);
        for one in own.iter().rev() {
            whole = Wrap::new(Some(whole), one.kind.clone());
        }
        *wrap = Some(whole);
    };
    let mut block = Block::clone(block);
    match &mut block {
        Block::Paragraph(paragraph) => place(&mut paragraph.wrap),
        Block::Table(table) => place(&mut table.wrap),
        Block::Other(other) => place(&mut other.wrap),
    }
    Arc::new(block)
}

/// Reads a file, whose kind is that of the part it is in or what it begins with. Nothing outside of
/// it is read.
fn read(data: &[u8], content_type: &str, depth: usize) -> Option<Document> {
    if data.starts_with(b"PK") {
        return docx::read_at(Package::open(data.to_vec()).ok()?, depth + 1).ok();
    }
    if data.starts_with(b"{\\rtf") {
        return rtf::read(data).ok();
    }
    if ferroui_openxml::flat::is_flat(data) {
        return docx::read_at(ferroui_openxml::flat::read(data).ok()?, depth + 1).ok();
    }
    if html::is_archive(data) {
        return html::read_archive(data);
    }
    let text = html::text_of_file(data);
    Some(match content_type {
        "text/plain" => Fragment::from_text(&text).to_document(),
        _ => html::read(&text, None),
    })
}

impl Document {
    /// Puts the text of the files that are in it into their places. What cannot be read stays as
    /// it is. `depth` says in how many others this document is itself.
    pub(crate) fn take_in_files(&mut self, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        let mut chunks = Vec::new();
        for (_, story) in self.stories() {
            chunks_in(&story.blocks, &mut chunks);
        }
        if chunks.is_empty() {
            return;
        }
        let mut editor = Editor::new(self.clone());
        let mut texts = Texts::default();
        for chunk in &chunks {
            let part = || {
                let id = chunk.attr_ns(Ns::R, "id")?;
                let resource = self.resources.of_attribute(id)?;
                let part = self.package.part(&resource.target)?;
                let inside = read(&part.data().ok()?, part.content_type(), depth)?;
                Some(Fragment::new(inside, true))
            };
            let Some(fragment) = part() else { continue };
            // Else the styles of this document say how those of the same name look.
            let keeps_looks = chunk
                .child(Ns::W, "altChunkPr")
                .and_then(|props| props.child(Ns::W, "matchSrc"))
                .is_some_and(|props| {
                    let value = props.attr_ns(Ns::W, "val");
                    !matches!(value, Some("0" | "false" | "off"))
                });
            let mode = if keeps_looks {
                PasteMode::KeepSource
            } else {
                PasteMode::UseDestination
            };
            texts.insert(Arc::as_ptr(chunk), editor.taken(&fragment, mode));
        }
        *self = editor.into_document();
        let stories: Vec<_> = self
            .stories()
            .map(|(id, story)| (id, Arc::clone(story)))
            .collect();
        for (id, story) in stories {
            let mut found = Vec::new();
            chunks_in(&story.blocks, &mut found);
            if !found.is_empty() {
                let mut blocks = with_texts(&story.blocks, &texts);
                // A text ends with a paragraph.
                if !matches!(
                    blocks.last().map(|block| &**block),
                    Some(Block::Paragraph(_))
                ) {
                    blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
                }
                let kind = story.kind;
                self.set_story(id, Arc::new(Story { kind, blocks }));
            }
        }
    }
}
