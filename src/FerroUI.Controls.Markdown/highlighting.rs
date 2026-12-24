//! Syntax highlighting of fenced code blocks.
//!
//! The control colours a code block only through a highlighter the application sets
//! ([`MarkdownTextBlock::set_code_highlighter`](crate::MarkdownTextBlock::set_code_highlighter)),
//! so an application that does not highlight links no grammar engine. With the feature
//! `textmate`, [`TextMateCodeHighlighter`](crate::TextMateCodeHighlighter) is one built on the
//! TextMate grammars and themes of `ferroui-textmate`.

use ferroui_base::media::Color;
use std::ops::Range;
use std::rc::Rc;

/// A run of a code block with its own look, from a [`MarkdownCodeHighlighter`].
#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownCodeToken {
    /// The bytes of the code the token covers. Tokens are in order and do not overlap; one that
    /// does, or that does not fall on character boundaries, is left out.
    pub range: Range<usize>,
    /// The colour of the text; `None` keeps the code foreground of the control.
    pub foreground: Option<Color>,
    pub is_bold: bool,
    pub is_italic: bool,
}

impl MarkdownCodeToken {
    /// A token with a colour.
    pub fn new(range: Range<usize>, foreground: Option<Color>) -> Self {
        Self { range, foreground, is_bold: false, is_italic: false }
    }
}

/// Colours a code block: takes the language of the fence (`rust` for ```` ```rust ````) and the
/// code, and gives its tokens. A language it does not know gives no tokens.
pub type MarkdownCodeHighlighter = Rc<dyn Fn(&str, &str) -> Vec<MarkdownCodeToken>>;
