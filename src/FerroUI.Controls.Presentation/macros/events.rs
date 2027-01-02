//! What macros get to know of what the user does, and of a show.

use super::deck::OpenDeck;
use super::{as_deck, PresentationMacros};
use crate::editor::PresentationEditor;
use crate::session::SessionChange;
use crate::show::ShowSession;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_presentation_automation::Asked;
use ferroui_visualbasic_runtime::Value;
use std::cell::Cell;
use std::rc::Rc;

/// What happens in a show that macros can follow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Moment {
    Begin,
    Slide,
    End,
}

/// What is followed of a show that runs.
pub(super) struct ShowPlace {
    pub deck: u64,
    pub is_over: Rc<Cell<bool>>,
    _subscriptions: [Subscription; 2],
}

impl PresentationMacros {
    /// Lets the macros know of something now, also while one runs.
    fn notify(&self, event: &str, arguments: impl FnOnce() -> Vec<Value>) {
        if !self.powerpoint().has_listeners() {
            return;
        }
        for deck in self.powerpoint().notify(event, &arguments()) {
            if let Some(deck) = self.deck(deck) {
                self.runner().go_on(&deck.macros);
            }
        }
    }

    /// The same for a presentation when no macro runs.
    pub(super) fn tell_later(
        &self,
        deck: &Rc<OpenDeck>,
        event: &'static str,
        arguments: impl FnOnce(&Self, &Rc<OpenDeck>) -> Vec<Value> + 'static,
    ) {
        if !self.powerpoint().has_listeners() {
            return;
        }
        let deck = deck.clone();
        self.later(move |this| this.notify(event, || arguments(this, &deck)));
    }

    fn presentation(&self, deck: &Rc<OpenDeck>) -> Vec<Value> {
        vec![self.powerpoint().presentation_object(&as_deck(deck)).into()]
    }

    pub(super) fn tell_opened(&self, deck: &Rc<OpenDeck>) {
        let events = match deck.session.path() {
            Some(_) => ["PresentationOpen", "AfterPresentationOpen"],
            None => ["NewPresentation", "AfterNewPresentation"],
        };
        events.into_iter().for_each(|event| self.tell_later(deck, event, Self::presentation));
    }

    pub(super) fn tell_activated(&self, before: Option<Rc<OpenDeck>>, deck: &Rc<OpenDeck>) {
        let both = |this: &Self, deck: &Rc<OpenDeck>| {
            let own = as_deck(deck);
            vec![this.powerpoint().presentation_object(&own).into(), this.powerpoint().window_object(&own).into()]
        };
        if let Some(before) = before {
            self.tell_later(&before, "WindowDeactivate", both);
        }
        self.tell_later(deck, "WindowActivate", both);
    }

    /// Something is different in the presentation of an editor.
    pub(super) fn session_changed(&self, editor: &PresentationEditor, change: SessionChange) {
        let is_known = self.is_running() || self.is_telling.get() || !self.powerpoint().has_listeners();
        let Some(deck) = self.deck_of(editor).filter(|_| !is_known) else { return };
        if change.document {
            for slide in deck.new_slides() {
                self.tell_later(&deck, "PresentationNewSlide", move |this, deck| {
                    this.powerpoint().slide_object(&as_deck(deck), slide).map(Value::from).into_iter().collect()
                });
            }
        }
        if (change.selection || change.slides || change.view) && !deck.is_selecting.replace(true) {
            let selected = deck.clone();
            self.later(move |this| {
                selected.is_selecting.set(false);
                this.notify("WindowSelectionChange", || {
                    vec![this.powerpoint().selection_object(&as_deck(&selected)).into()]
                });
            });
        }
    }

    /// Asks the macros whether the user may save or close the presentation of an editor, and goes on when
    /// none of them cancels it.
    pub(crate) fn ask_before(
        &self,
        editor: &PresentationEditor,
        event: &str,
        then: impl FnOnce(&PresentationEditor) + 'static,
    ) {
        let deck = self.deck_of(editor).filter(|_| !self.is_running() && self.powerpoint().has_listeners());
        let Some(deck) = deck else { return then(editor) };
        let arguments = self.presentation(&deck);
        match self.powerpoint().ask_listeners(event, &arguments) {
            Asked::Done(true) => {}
            Asked::Done(false) => then(editor),
            Asked::Waits(waits) => {
                let Some(waits) = self.deck(waits) else { return then(editor) };
                let (own, weak) = (self.own.clone(), editor.to_ref().downgrade());
                self.runner().go_on_then(&waits.macros, move |result| {
                    let is_cancelled = result.is_ok_and(|value| value.to_bool().unwrap_or(false));
                    let (Some(this), Some(editor)) = (own.upgrade(), weak.upgrade()) else { return };
                    if !is_cancelled {
                        // The step of the macro ends before the presentation is saved or closed.
                        this.later(move |_| then(&editor));
                    }
                });
            }
        }
    }

    /// Lets the macros know of what was done with the presentation of an editor.
    pub(crate) fn tell_of(&self, editor: &PresentationEditor, event: &'static str) {
        let Some(deck) = self.deck_of(editor) else { return };
        if event == "PresentationClose" {
            // Later there is nothing any more that the macros could look at.
            self.notify(event, || self.presentation(&deck));
        } else {
            self.tell_later(&deck, event, Self::presentation);
        }
    }

    // Shows

    pub(super) fn follow_show(&self, deck: &Rc<OpenDeck>, show: &Rc<ShowSession>) {
        let (id, is_over) = (deck.id, Rc::new(Cell::new(false)));
        let (own, ends) = (self.own.clone(), is_over.clone());
        let changed = show.changed(move |change| {
            let Some(this) = own.upgrade() else { return };
            if change.slide {
                this.post_moment(id, Moment::Slide);
            }
            if change.ended && !ends.replace(true) {
                this.post_moment(id, Moment::End);
            }
        });
        let own = self.own.clone();
        let asked = show.macro_asked(move |name, shape| {
            let (own, name) = (own.clone(), name.to_owned());
            // The show is still at work with the click.
            let run = move || {
                if let Some(this) = own.upgrade() {
                    this.run_for_shape(id, &name, shape);
                }
            };
            Dispatcher::ui_thread().post_local(run, DispatcherPriority::INPUT);
        });
        let place = ShowPlace { deck: id, is_over, _subscriptions: [changed, asked] };
        self.shows.borrow_mut().retain(|show| show.deck != id);
        self.shows.borrow_mut().push(place);
        self.post_moment(id, Moment::Begin);
        self.post_moment(id, Moment::Slide);
    }

    /// Whether a show of a presentation runs that did not end yet.
    pub(super) fn is_shown(&self, deck: u64) -> bool {
        self.shows.borrow().iter().any(|show| show.deck == deck && !show.is_over.get())
    }

    fn post_moment(&self, deck: u64, moment: Moment) {
        let own = self.own.clone();
        let tell = move || {
            if let Some(this) = own.upgrade() {
                this.tell_moment(deck, moment);
            }
        };
        Dispatcher::ui_thread().post_local(tell, DispatcherPriority::INPUT);
    }

    /// Runs the macros for a moment of a show: the procedures for its event, and the macros with the names
    /// that PowerPoint knows.
    fn tell_moment(&self, deck: u64, moment: Moment) {
        let Some(deck) = self.deck(deck) else { return };
        let own = as_deck(&deck);
        let window = || vec![self.powerpoint().show_object(&own).into()];
        match moment {
            Moment::Begin => self.notify("SlideShowBegin", window),
            Moment::Slide => {
                self.notify("SlideShowNextSlide", window);
                self.run_known(&deck, "OnSlideShowPageChange", window);
            }
            Moment::End => {
                self.shows.borrow_mut().retain(|show| show.deck != deck.id || !show.is_over.get());
                self.notify("SlideShowEnd", || self.presentation(&deck));
                self.run_known(&deck, "OnSlideShowTerminate", window);
            }
        }
    }

    /// Runs a macro when there is one with this name.
    fn run_known(&self, deck: &Rc<OpenDeck>, name: &str, arguments: impl FnOnce() -> Vec<Value>) {
        if deck.macros.is_enabled() && deck.macros.compilation().program.procedure_named(name).is_some() {
            self.run_in(deck, name, arguments());
        }
    }
}
