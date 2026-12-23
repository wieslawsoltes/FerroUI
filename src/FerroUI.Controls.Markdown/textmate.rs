//! A code highlighter on the TextMate grammars and themes of `ferroui-textmate` (feature
//! `textmate`).

use crate::highlighting::{MarkdownCodeHighlighter, MarkdownCodeToken};
use ferroui_base::media::Color;
use ferroui_textmate::{BundledCatalog, FontStyle, Grammar, Registry, Theme, TokenizeOptions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The lines of one code block that are tokenized; the rest of the block is plain.
const MAX_LINES: usize = 5000;

/// Highlights the code blocks of a [`MarkdownTextBlock`](crate::MarkdownTextBlock) with TextMate
/// grammars: the language of a fence is looked up by its identifier, alias or file extension.
pub struct TextMateCodeHighlighter {
    registry: Registry,
    theme: Theme,
    /// Language name (lower case) to grammar scope.
    scopes: HashMap<String, String>,
    grammars: RefCell<HashMap<String, Option<Rc<Grammar>>>>,
}

impl TextMateCodeHighlighter {
    /// A highlighter with the grammars of `registry` and the colours of `theme`. Languages are
    /// added with [`add_language`](Self::add_language).
    pub fn new(registry: Registry, theme: Theme) -> Self {
        Self { registry, theme, scopes: HashMap::new(), grammars: RefCell::new(HashMap::new()) }
    }

    /// A highlighter with the grammars and languages of `catalog` (the bundled grammars with the
    /// feature `bundled-grammars` of `ferroui-textmate`, and the packages the application
    /// supplied) and the colours of `theme`.
    pub fn from_catalog(catalog: &BundledCatalog, theme: Theme) -> ferroui_textmate::Result<Self> {
        let mut highlighter = Self::new(catalog.registry()?, theme);
        for language in catalog.languages() {
            let Some(scope) = &language.scope_name else { continue };
            let names = std::iter::once(language.id.as_str())
                .chain(language.aliases.iter().map(String::as_str))
                .chain(language.extensions.iter().map(|extension| extension.trim_start_matches('.')));
            for name in names {
                highlighter.scopes.entry(name.to_lowercase()).or_insert_with(|| scope.clone());
            }
        }
        Ok(highlighter)
    }

    /// Highlights the fences named `language` (any case) with the grammar of `scope`.
    pub fn add_language(&mut self, language: &str, scope: &str) {
        self.scopes.insert(language.to_lowercase(), scope.to_owned());
    }

    /// The highlighter to give the control.
    pub fn into_highlighter(self) -> MarkdownCodeHighlighter {
        let this = Rc::new(self);
        Rc::new(move |language: &str, code: &str| this.highlight(language, code))
    }

    fn grammar(&self, language: &str) -> Option<Rc<Grammar>> {
        let scope = self.scopes.get(&language.to_lowercase())?;
        if let Some(grammar) = self.grammars.borrow().get(scope) {
            return grammar.clone();
        }
        let grammar = self.registry.load_grammar(scope).ok().map(Rc::new);
        self.grammars.borrow_mut().insert(scope.clone(), grammar.clone());
        grammar
    }

    /// The tokens of `code` in `language`.
    pub fn highlight(&self, language: &str, code: &str) -> Vec<MarkdownCodeToken> {
        let Some(grammar) = self.grammar(language) else { return Vec::new() };
        let defaults = self.theme.defaults();
        let mut tokens = Vec::new();
        let mut state = None;
        let mut line_start = 0;
        for line in code.split('\n').take(MAX_LINES) {
            let Ok(result) = grammar.tokenize_line_with_options(line, state.as_ref(), TokenizeOptions::default(), None)
            else {
                break;
            };
            // Token positions are UTF-16 code units; the control takes bytes.
            let mut utf16_to_byte = Vec::with_capacity(line.len() + 1);
            for (byte, c) in line.char_indices() {
                for _ in 0..c.len_utf16() {
                    utf16_to_byte.push(byte);
                }
            }
            utf16_to_byte.push(line.len());
            let byte_at = |unit: usize| utf16_to_byte.get(unit).copied().unwrap_or(line.len());
            for token in &result.tokens {
                let style = self.theme.match_scopes(&token.scopes);
                let foreground = style.foreground.filter(|color| Some(*color) != defaults.foreground);
                let is_bold = style.font_style.contains(FontStyle::BOLD);
                let is_italic = style.font_style.contains(FontStyle::ITALIC);
                if foreground.is_none() && !is_bold && !is_italic {
                    continue;
                }
                let start = line_start + byte_at(token.start_index);
                let end = line_start + byte_at(token.end_index);
                if end <= start {
                    continue;
                }
                tokens.push(MarkdownCodeToken {
                    range: start..end,
                    foreground: foreground.map(|color| Color::from_argb(color.a, color.r, color.g, color.b)),
                    is_bold,
                    is_italic,
                });
            }
            if result.stopped_early {
                break;
            }
            state = Some(result.rule_stack);
            line_start += line.len() + 1;
        }
        tokens
    }
}
