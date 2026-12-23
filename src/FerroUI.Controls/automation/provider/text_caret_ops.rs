//! The caret part of the text pattern a native accessibility bridge reads (#430): the length of
//! the text, the selection (or the caret) and the text of a span, in UTF-16 offsets, and the
//! changes of the selection. With them a screen reader follows the caret of every text control;
//! the span operations ([`TextSpanOps`](super::TextSpanOps)) stay with an editor.
//!
//! A bridge is linked into every application, so it holds none of this logic: it asks
//! [`text_caret_ops`], which answers once a text control has created its automation peer
//! ([`install_text_caret_ops`]). An application without a text control links none of the code
//! below.

use super::text_span_ops::offsets_of;
use super::{ITextProvider, ITextProvider2};
use crate::automation::peers::AutomationPeer;
use ferroui_base::reactive::IDisposable;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// The caret reads of the text provider of a peer whose ranges report their UTF-16 offsets
/// ([`ITextRangeProvider::text_offsets`](super::ITextRangeProvider::text_offsets)). Each answers
/// `None` for a peer without a text provider (a password box offers none) or whose element is
/// gone.
pub trait TextCaretOps {
    /// The span of the whole text.
    fn document_span(&self, peer: &AutomationPeer) -> Option<Range<usize>>;
    /// The first selected span, or else the caret.
    fn selection_span(&self, peer: &AutomationPeer) -> Option<Range<usize>>;
    /// The text of a span; a span that leaves the text or splits a surrogate pair is not answered.
    fn string(&self, peer: &AutomationPeer, span: Range<usize>) -> Option<String>;
    /// Observes the changes of the selection, the moves of the caret included.
    fn selection_changed(&self, peer: &AutomationPeer, handler: Rc<dyn Fn()>) -> Option<Rc<dyn IDisposable>>;
}

struct RangeTextCaretOps;

ferroui_base::ferro_thread_local! {
    /// The caret reads, from the creation of the first automation peer of a text control on the
    /// thread.
    static TEXT_CARET_OPS: Cell<Option<&'static dyn TextCaretOps>> = const { Cell::new(None) };
}

/// The caret reads, once a text control of the thread has created its automation peer; `None`
/// before, and in an application without a text control.
pub fn text_caret_ops() -> Option<&'static dyn TextCaretOps> {
    TEXT_CARET_OPS.get()
}

/// Makes [`text_caret_ops`] answer: what the automation peer of a text control does when it is
/// created, before a bridge wraps it. The peer of a text control of another crate, whose text
/// provider's ranges report their offsets, calls it too.
pub fn install_text_caret_ops() {
    TEXT_CARET_OPS.set(Some(&RangeTextCaretOps));
}

impl TextCaretOps for RangeTextCaretOps {
    fn document_span(&self, peer: &AutomationPeer) -> Option<Range<usize>> {
        offsets_of(peer.get_provider::<dyn ITextProvider>()?.document_range().ok()?.as_ref())
    }

    fn selection_span(&self, peer: &AutomationPeer) -> Option<Range<usize>> {
        let text = peer.get_provider::<dyn ITextProvider>()?;
        let selection = text.get_selection().ok()?;
        selection.iter().find_map(|range| offsets_of(range.as_ref())).or_else(|| {
            let caret = peer.get_provider::<dyn ITextProvider2>()?.get_caret_range().ok()?.range?;
            offsets_of(caret.as_ref())
        })
    }

    fn string(&self, peer: &AutomationPeer, span: Range<usize>) -> Option<String> {
        let text = peer.get_provider::<dyn ITextProvider>()?.document_range().ok()?.get_text(None).ok()?;
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(units.get(span)?).ok()
    }

    fn selection_changed(&self, peer: &AutomationPeer, handler: Rc<dyn Fn()>) -> Option<Rc<dyn IDisposable>> {
        peer.get_provider::<dyn ITextProvider>()?.text_selection_changed(handler).ok()
    }
}
