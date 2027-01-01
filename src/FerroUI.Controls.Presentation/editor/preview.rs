//! Playing the transition and the animations of a slide in the editor, and starting a show.

use super::dialogs::Questions;
use super::PresentationEditor;
use crate::canvas::{ink_shape, INK};
use crate::panes::form::label;
use crate::show::{ShowHost, ShowPreview, ShowSession, ShowSurface};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_presentation::model::SheetRef;
use ferroui_presentation::transition::Transition;
use std::rc::Rc;
use std::sync::Arc;

/// What plays over the slide that is edited.
pub(super) struct Preview {
    session: Rc<ShowSession>,
    _changes: [Subscription; 2],
}

impl PresentationEditor {
    pub(super) fn preview_transition(&self) -> bool {
        self.play(ShowPreview::Transition)
    }

    pub(super) fn preview_animations(&self) -> bool {
        self.play(ShowPreview::Animations)
    }

    /// Plays something of the slide over the slide that is edited. An edit or another slide ends
    /// it, and so does starting it again.
    pub fn play(&self, preview: ShowPreview) -> bool {
        self.stop_preview();
        let Some(session) = self.session() else { return false };
        let Some(slide) = session.read(|editor| match editor.view() {
            SheetRef::Slide(slide) => Some(slide),
            _ => None,
        }) else {
            return false;
        };
        session.edit(|editor| editor.leave_text());
        let show = ShowSession::preview(session.renderer(), Arc::new(session.document()), slide, preview);
        let surface = ShowSurface::new();
        surface.show(&show);
        self.canvas().set_preview(Some(&surface));
        let (weak, shown, of) = (self.to_ref().downgrade(), surface.downgrade(), Rc::downgrade(&show));
        let played = show.changed(move |change| {
            if let (Some(surface), Some(show)) = (shown.upgrade(), of.upgrade()) {
                if change.look || change.slide {
                    surface.show(&show);
                }
            }
            if change.ended {
                let weak = weak.clone();
                let stop = move || {
                    if let Some(this) = weak.upgrade() {
                        this.stop_preview();
                    }
                };
                Dispatcher::ui_thread().post_local(stop, DispatcherPriority::INPUT);
            }
        });
        let weak = self.to_ref().downgrade();
        let edited = session.changed(move |change| {
            if let (Some(this), true) = (weak.upgrade(), change.document || change.view || change.selection) {
                this.stop_preview();
            }
        });
        *self.preview.borrow_mut() = Some(Preview { session: show, _changes: [played, edited] });
        true
    }

    /// Whether a transition or animations are played over the slide.
    pub fn is_playing(&self) -> bool {
        self.preview.borrow().is_some()
    }

    /// Ends what plays over the slide.
    pub fn stop_preview(&self) {
        if let Some(preview) = self.preview.take() {
            self.canvas().set_preview(None);
            drop(preview.session);
        }
    }

    /// The show that runs, when one does.
    pub fn show(&self) -> Option<Rc<ShowSession>> {
        self.show.borrow().as_ref().map(|host| Rc::clone(host.session()))
    }

    #[cfg(test)]
    pub(crate) fn show_host(&self) -> Option<Rc<ShowHost>> {
        self.show.borrow().clone()
    }

    /// Gives the shows something that plays their sounds and videos.
    pub fn set_show_media(&self, media: Option<Rc<dyn crate::show::ShowMedia>>) {
        *self.show_media.borrow_mut() = media;
    }

    pub(super) fn start_show(&self, from_start: bool, has_presenter: bool) -> bool {
        self.run_show(from_start, has_presenter, false)
    }

    /// Starts a show that keeps how long each slide is seen.
    pub(super) fn rehearse(&self) -> bool {
        self.run_show(true, false, true)
    }

    fn run_show(&self, from_start: bool, has_presenter: bool, rehearses: bool) -> bool {
        let Some(session) = self.session().filter(|_| self.show.borrow().is_none()) else { return false };
        self.stop_preview();
        session.preview(None);
        session.edit(|editor| editor.leave_text());
        let document = Arc::new(session.document());
        if document.slide_count() == 0 {
            return false;
        }
        let show = ShowSession::new(session.renderer(), document);
        show.set_media(self.show_media.borrow().clone());
        let first = show.read(|show| show.order().first().copied()).unwrap_or(0);
        let current = session.read(|editor| editor.slide()).unwrap_or(0);
        if rehearses {
            show.begin_rehearsal();
        }
        let weak = self.to_ref().downgrade();
        let done = move || {
            if let Some(this) = weak.upgrade() {
                this.end_show();
            }
        };
        let host = ShowHost::start(self, &show, if from_start { first } else { current }, has_presenter, done);
        let has_started = host.is_some();
        *self.show.borrow_mut() = host;
        has_started
    }

    fn end_show(&self) {
        let Some(host) = self.show.take() else { return };
        let Some(session) = self.session() else { return };
        let show = host.session();
        // The editor shows the slide that was seen last.
        let last = show.read(|show| show.viewed().last().copied());
        if let Some(slide) = last.filter(|slide| *slide < session.read(|editor| editor.document().slide_count())) {
            session.edit(|editor| editor.select_slides(&[slide], slide));
        }
        self.canvas().focus();
        if self.is_read_only() {
            return;
        }
        if show.is_rehearsing() {
            self.ask_for_timings(show);
        } else if !show.all_strokes().is_empty() {
            self.ask_for_ink(show);
        }
    }

    fn ask_for_timings(&self, show: &Rc<ShowSession>) {
        let Some(times) = show.rehearsed().filter(|times| times.iter().any(Option::is_some)) else { return };
        let Some(session) = self.session() else { return };
        let total: f64 = times.iter().flatten().sum();
        let questions = Questions::new();
        questions.add(label(&format!(
            "The total time for your slide show was {}. Do you want to save the new slide timings?",
            crate::show::time_text(total)
        )));
        self.ask("Rehearse Timings", &questions, &[("Save", false)], None, move |_, _| {
            session.edit(|editor| {
                editor.change_document("Rehearse Timings", |document| {
                    for (slide, time) in times.iter().enumerate() {
                        let Some(time) = time else { continue };
                        document.change_slide(slide, |sheet| {
                            let mut transition = Transition::of_sheet(sheet);
                            transition.after = Some(time.round());
                            transition.set_on(sheet);
                        });
                    }
                    true
                })
            });
            true
        });
    }

    fn ask_for_ink(&self, show: &Rc<ShowSession>) {
        let Some(session) = self.session() else { return };
        let strokes = show.all_strokes();
        let questions = Questions::new();
        questions.add(label("Do you want to keep your ink annotations?"));
        self.ask("Slide Show", &questions, &[("Keep", false)], None, move |_, _| {
            session.edit(|editor| {
                editor.change_document("Ink", |document| {
                    for stroke in &strokes {
                        let color = stroke.color.to_uint32();
                        let width = stroke.width * 72.0 / 96.0;
                        let shape = ink_shape(&stroke.points, 0.5, color, width, stroke.is_highlighter);
                        if let Some(shape) = shape {
                            document.change_slide(stroke.slide, |sheet| {
                                sheet.add_shape(shape, INK);
                            });
                        }
                    }
                    true
                })
            });
            true
        });
    }
}
