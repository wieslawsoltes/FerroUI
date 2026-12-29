use std::rc::Rc;

use crate::media::text_formatting::{TextRun, TextRunProperties};
use crate::utilities::{ReadOnlyMemory, ValueSpan};

/// Produces `TextRun` objects that are used by the `TextFormatter`.
pub trait ITextSource {
    /// Gets a `TextRun` for specified text source index (UTF-16 code units).
    fn get_text_run(&self, text_source_index: i32) -> Option<Rc<dyn TextRun>>;

    /// The text of a source that is one string, whose run at an index follows from the text and
    /// the overrides from there on alone; `None` for any other source. A text run cache tells
    /// from it which paragraphs a change of the text left as they were (a FerroUI addition).
    #[doc(hidden)]
    fn source_text(&self) -> Option<SourceText> {
        None
    }
}

/// The text of a source that is one string ([`ITextSource::source_text`]).
#[doc(hidden)]
#[derive(Clone)]
pub struct SourceText {
    /// The text, from index 0 on.
    pub text: ReadOnlyMemory<u16>,
    /// The properties of what no override is for.
    pub default_properties: Rc<dyn TextRunProperties>,
    /// The properties of ranges of the text.
    pub overrides: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    /// Whether the source gives the end of a paragraph after the text.
    pub ends_paragraph: bool,
}
