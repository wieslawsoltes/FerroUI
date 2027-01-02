//! Playing the transition and the animations of a slide in the editor, and starting a show.

use super::dialogs::Questions;
use super::PresentationEditor;
use crate::canvas::{ink_shape, INK};
use crate::panes::form::label;
use crate::show::{ShowHost, ShowPreview, ShowSession, ShowSurface};
use crate::util::subscribe;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::SheetRef;
use ferroui_presentation::show::{ShowKind, ShowSettings, SoundDecoder};
use ferroui_presentation::transition::Transition;
use std::rc::Rc;
use std::sync::Arc;

/// What plays over the slide that is edited.
pub(super) struct Preview {
    session: Rc<ShowSession>,
    kind: ShowPreview,
    _changes: [Subscription; 2],
}

/// How the editor starts a show.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShowWay {
    /// As the settings of the presentation say, mostly on the whole screen.
    Screen,
    Presenter,
    /// It keeps how long each slide is seen.
    Rehearsal,
    /// In a window, for someone who reads it.
    Window,
}

impl PresentationEditor {
    pub(super) fn preview_transition(&self) -> bool {
        self.play(ShowPreview::Transition)
    }

    pub(super) fn preview_animations(&self) -> bool {
        self.play(ShowPreview::Animations)
    }

    /// Whether there is something that plays sounds and videos.
    pub(super) fn can_play_media(&self) -> bool {
        self.show_media.borrow().is_some()
    }

    /// Whether a sound or a video is played over the slide.
    pub(super) fn is_playing_media(&self) -> bool {
        let preview = self.preview.borrow();
        preview.as_ref().is_some_and(|preview| matches!(preview.kind, ShowPreview::Media(_)))
    }

    /// Where the sound or the video is that is played over the slide, in milliseconds.
    pub(super) fn position_of_media(&self) -> Option<f64> {
        let preview = self.preview.borrow();
        let preview = preview.as_ref()?;
        let ShowPreview::Media(shape) = preview.kind else { return None };
        preview.session.media_position(shape)
    }

    /// Plays the selected sound or video over the slide, or stops it.
    pub(super) fn play_media(&self) -> bool {
        if self.is_playing_media() {
            self.stop_preview();
            return true;
        }
        let media = self.session().and_then(|session| session.read(|editor| editor.selected_media().first().copied()));
        media.is_some_and(|(shape, _)| self.play(ShowPreview::Media(shape)))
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
        let media = self.show_media.borrow().clone();
        let show = ShowSession::preview(session.renderer(), Arc::new(session.document()), slide, preview, media);
        if matches!(preview, ShowPreview::Media(_)) && show.players().is_empty() {
            return false;
        }
        let surface = ShowSurface::new();
        surface.show(&show);
        surface.show_players(&show);
        self.canvas().set_preview(Some(&surface));
        let (weak, shown, of) = (self.to_ref().downgrade(), surface.downgrade(), Rc::downgrade(&show));
        let played = show.changed(move |change| {
            if let (Some(surface), Some(show)) = (shown.upgrade(), of.upgrade()) {
                if change.look || change.slide {
                    surface.show(&show);
                }
                if change.media {
                    surface.show_players(&show);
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
        if matches!(preview, ShowPreview::Media(_)) {
            self.post_status();
        }
        *self.preview.borrow_mut() = Some(Preview { session: show, kind: preview, _changes: [played, edited] });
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
            if matches!(preview.kind, ShowPreview::Media(_)) {
                self.post_status();
            }
        }
    }

    /// The show that runs, when one does.
    pub fn show(&self) -> Option<Rc<ShowSession>> {
        self.show.borrow().as_ref().map(|host| Rc::clone(host.session()))
    }

    /// Calls a handler with every show that starts, until the subscription is dropped.
    pub fn show_started(&self, handler: impl Fn(&Rc<ShowSession>) + 'static) -> Subscription {
        subscribe(&self.show_handlers, Rc::new(handler))
    }

    #[cfg(any(test, feature = "macros"))]
    pub(crate) fn show_host(&self) -> Option<Rc<ShowHost>> {
        self.show.borrow().clone()
    }

    /// Gives the shows something that plays their sounds and videos.
    pub fn set_show_media(&self, media: Option<Rc<dyn crate::show::ShowMedia>>) {
        *self.show_media.borrow_mut() = media;
    }

    /// What reads the samples of sounds that are in files of other kinds than WAV, and MP3 with the
    /// feature `mp3`: they are heard in an exported video with it.
    pub fn set_sound_decoder(&self, decoder: Option<SoundDecoder>) {
        *self.sound_decoder.borrow_mut() = decoder;
    }

    pub(super) fn sound_decoder(&self) -> Option<SoundDecoder> {
        self.sound_decoder.borrow().clone()
    }

    pub(super) fn start_show(&self, from_start: bool, way: ShowWay) -> bool {
        let current = || self.session().and_then(|session| session.read(Editor::slide));
        self.start_show_at(if from_start { None } else { Some(current().unwrap_or(0)) }, way)
    }

    /// Starts a show at a slide, or at the first one that it has.
    pub(super) fn start_show_at(&self, slide: Option<usize>, way: ShowWay) -> bool {
        let Some(session) = self.session().filter(|_| self.show.borrow().is_none()) else { return false };
        self.stop_preview();
        session.preview(None);
        session.edit(|editor| editor.leave_text());
        let document = Arc::new(session.document());
        if document.slide_count() == 0 {
            return false;
        }
        let mut settings = document.show_properties().as_ref().map(ShowSettings::read).unwrap_or_default();
        if way == ShowWay::Window {
            settings.kind = ShowKind::Browsed;
        }
        let show = ShowSession::with_settings(session.renderer(), document, settings);
        show.set_media(self.show_media.borrow().clone());
        let first = show.read(|show| show.order().first().copied()).unwrap_or(0);
        if way == ShowWay::Rehearsal {
            show.begin_rehearsal();
        }
        let weak = self.to_ref().downgrade();
        let done = move || {
            if let Some(this) = weak.upgrade() {
                this.end_show();
            }
        };
        let has_presenter = way == ShowWay::Presenter;
        let host = ShowHost::start(self, &show, slide.unwrap_or(first), has_presenter, done);
        let has_started = host.is_some();
        *self.show.borrow_mut() = host;
        if has_started {
            self.show_handlers.snapshot().iter().for_each(|(_, handler)| handler(&show));
        }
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
        if self.is_locked() {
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
