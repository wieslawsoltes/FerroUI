//! The sounds and videos of a show with the media players of FerroUI. The application gives the
//! one of its platform; see the crates `ferroui-media-video-*`.

use super::media::{ShowMedia, ShowMediaFile, ShowPlayer};
use ferroui_base::media::Stretch;
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_media::MediaError;
use ferroui_media_video::{MediaPlaybackState, MediaPlayer, MediaSource};
use ferroui_media_video_controls::{MediaPlayerElement, MediaPlayerProviderFactory};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Opens the sounds and videos of a show in media players. A player needs the graphics device of
/// the window, so it is opened when its control is in one.
pub struct MediaElementPlayers {
    factory: Rc<MediaPlayerProviderFactory>,
}

impl MediaElementPlayers {
    /// Players from what makes the players and the textures of the platform.
    pub fn new(factory: Rc<MediaPlayerProviderFactory>) -> Rc<Self> {
        Rc::new(Self { factory })
    }
}

impl ShowMedia for MediaElementPlayers {
    fn open(&self, file: &ShowMediaFile) -> Option<Rc<dyn ShowPlayer>> {
        let player = Rc::new(ElementPlayer::new(Rc::clone(&self.factory), file.clone()));
        let weak = Rc::downgrade(&player);
        player
            .element
            .attached_to_visual_tree(move |_| {
                if let Some(player) = weak.upgrade() {
                    player.open();
                }
            })
            .detach();
        Some(Rc::new(HeldPlayer(player)))
    }
}

/// How often a player looks where it is while it plays.
const STEP: Duration = Duration::from_millis(50);

struct ElementPlayer {
    element: Ref<MediaPlayerElement>,
    factory: Rc<MediaPlayerProviderFactory>,
    file: ShowMediaFile,
    player: RefCell<Option<MediaPlayer>>,
    is_opening: Cell<bool>,
    /// Whether it plays once it is open, and from where.
    wanted: Cell<(bool, Option<Duration>)>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// Looks where the player is, as long as it plays.
    timer: RefCell<Option<Subscription>>,
    /// Whether the player has played since it was told to. Until then it is not over, although it
    /// does not play.
    has_started: Cell<bool>,
}

impl ElementPlayer {
    fn new(factory: Rc<MediaPlayerProviderFactory>, file: ShowMediaFile) -> Self {
        let element = MediaPlayerElement::new();
        element.set_is_hit_test_visible(false);
        element.set_are_transport_controls_enabled(false);
        element.set_stretch(Stretch::Fill);
        Self {
            element,
            factory,
            file,
            player: RefCell::default(),
            is_opening: Cell::new(false),
            wanted: Cell::default(),
            changed: RefCell::default(),
            timer: RefCell::default(),
            has_started: Cell::new(false),
        }
    }

    fn open(self: &Rc<Self>) {
        if self.is_opening.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        Dispatcher::ui_thread().spawn_local(async move {
            // A show goes on without what cannot be played.
            if Self::open_in(&weak).await.is_err() {
                if let Some(this) = weak.upgrade() {
                    this.wanted.set((false, None));
                    this.tell();
                }
            }
        });
    }

    async fn open_in(weak: &Weak<Self>) -> Result<(), MediaError> {
        let visual = {
            let this = weak.upgrade().ok_or_else(MediaError::cancelled)?;
            ElementComposition::get_element_visual(&this.element).ok_or_else(MediaError::cancelled)?
        };
        let interop = visual.compositor().try_get_composition_gpu_interop().await;
        let interop = interop.ok_or_else(MediaError::cancelled)?;
        let opened = {
            let this = weak.upgrade().ok_or_else(MediaError::cancelled)?;
            let (provider, importer) = (this.factory)(&*interop)?;
            let player = MediaPlayer::new(provider);
            let mut options = player.options();
            // A player goes back to the start of the file, and not to where it was cut.
            options.looping = this.file.is_looped && !this.is_cut();
            options.volume = this.file.volume_at(this.file.start(), None);
            player.set_options(options)?;
            this.element.set_media_player(Some(&player), Some(importer));
            *this.player.borrow_mut() = Some(player.clone());
            player.set_source(MediaSource::Resource {
                name: this.file.name.as_str().into(),
                content_type: this.file.content_type.as_str().into(),
                encoded: this.file.data.clone(),
            })
        };
        opened.await?;
        if let Some(this) = weak.upgrade() {
            if let (true, from) = this.wanted.get() {
                this.start(from);
            }
        }
        Ok(())
    }

    fn is_cut(&self) -> bool {
        self.file.cut.start > 0.0 || self.file.cut.end > 0.0
    }

    fn tell(&self) {
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// Plays from a time, or goes on. What is over starts again.
    fn start(self: &Rc<Self>, from: Option<Duration>) {
        let Some(player) = self.opened() else { return };
        let from = from.or_else(|| {
            let session = player.playback_session();
            let is_over = session.state == MediaPlaybackState::Ended
                || session.duration.is_some_and(|duration| session.position >= self.file.end(duration));
            is_over.then(|| self.file.start())
        });
        self.has_started.set(false);
        let weak = Rc::downgrade(self);
        Dispatcher::ui_thread().spawn_local(async move {
            if let Some(from) = from {
                let _ = player.seek(from).await;
            }
            // It may be stopped until it is at its start.
            if weak.upgrade().is_some_and(|this| this.wanted.get().0) {
                let _ = player.play().await;
            }
        });
        let weak = Rc::downgrade(self);
        let look = move || match weak.upgrade() {
            Some(this) => this.look(),
            None => false,
        };
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(look, STEP, DispatcherPriority::BACKGROUND));
    }

    /// Sets how loud it is where it is now, and ends it where it was cut. Returns whether it goes on.
    fn look(self: &Rc<Self>) -> bool {
        let Some(player) = self.opened() else { return false };
        let session = player.playback_session();
        match session.state {
            MediaPlaybackState::Playing if !self.has_started.replace(true) => self.tell(),
            MediaPlaybackState::Failed => {
                self.stop(&player);
                return false;
            }
            _ => {}
        }
        if !self.has_started.get() {
            return true;
        }
        let mut options = player.options();
        let volume = self.file.volume_at(session.position, session.duration);
        if (options.volume - volume).abs() > 0.005 {
            options.volume = volume;
            let _ = player.set_options(options);
        }
        let is_at_end = self.file.cut.end > 0.0
            && session.duration.is_some_and(|duration| session.position >= self.file.end(duration));
        if session.state != MediaPlaybackState::Ended && !is_at_end {
            return true;
        }
        if self.file.is_looped {
            self.start(Some(self.file.start()));
        } else {
            self.stop(&player);
        }
        false
    }

    /// Ends the playing at the end of the sound or the video.
    fn stop(&self, player: &MediaPlayer) {
        self.wanted.set((false, None));
        let _ = player.pause();
        if self.file.rewinds {
            let (player, start) = (player.clone(), self.file.start());
            Dispatcher::ui_thread().spawn_local(async move {
                let _ = player.seek(start).await;
            });
        }
        self.tell();
    }

    fn opened(&self) -> Option<MediaPlayer> {
        let player = self.player.borrow().clone();
        player.filter(|player| {
            !matches!(player.playback_session().state, MediaPlaybackState::Closed | MediaPlaybackState::Opening)
        })
    }
}

/// The player of a show. It holds the other one, which its timer and its tasks need to hold weakly.
struct HeldPlayer(Rc<ElementPlayer>);

impl ShowPlayer for HeldPlayer {
    fn control(&self) -> Option<Ref<Control>> {
        Some(self.0.element.clone().upcast())
    }

    fn play(&self, from: Option<Duration>) {
        self.0.wanted.set((true, from));
        self.0.start(from);
    }

    fn pause(&self) {
        self.0.wanted.set((false, None));
        self.0.timer.take();
        if let Some(player) = self.0.opened() {
            let _ = player.pause();
        }
    }

    fn is_playing(&self) -> bool {
        self.0.wanted.get().0
    }

    fn position(&self) -> Option<Duration> {
        let player = self.0.opened()?;
        // Until it plays from a place, it is where it was before.
        let place = self.0.wanted.get().1.filter(|_| !self.0.has_started.get());
        Some(place.unwrap_or_else(|| player.playback_session().position))
    }

    fn set_on_change(&self, changed: Rc<dyn Fn()>) {
        *self.0.changed.borrow_mut() = Some(changed);
    }
}

impl Drop for ElementPlayer {
    fn drop(&mut self) {
        self.element.set_media_player(None, None);
        if let Some(player) = self.player.take() {
            player.clear_source();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{run, settle};
    use ferroui_media::frames::{FrameLease, PresentationPolicy};
    use ferroui_media::MediaFuture;
    use ferroui_media_video::{MediaPlaybackSession, MediaPlayerProvider, NativeMediaSession};
    use ferroui_presentation::model::MediaCut;

    /// What the system would play: it is where the test says, and keeps what it is told.
    #[derive(Default)]
    struct Native {
        session: RefCell<MediaPlaybackSession>,
        told: RefCell<Vec<String>>,
    }

    impl Native {
        /// The time goes on to a place, in milliseconds.
        fn go_to(&self, player: &Rc<ElementPlayer>, time: u64) -> bool {
            self.session.borrow_mut().position = Duration::from_millis(time);
            let _ = player.opened().unwrap().poll();
            player.look()
        }

        fn told(&self) -> Vec<String> {
            self.told.take()
        }
    }

    impl NativeMediaSession for Native {
        fn state(&self) -> Result<MediaPlaybackSession, MediaError> {
            Ok(self.session.borrow().clone())
        }

        fn play(&self) -> MediaFuture<()> {
            self.session.borrow_mut().state = MediaPlaybackState::Playing;
            self.told.borrow_mut().push("play".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn pause(&self) -> Result<(), MediaError> {
            self.session.borrow_mut().state = MediaPlaybackState::Paused;
            self.told.borrow_mut().push("pause".to_owned());
            Ok(())
        }

        fn seek(&self, position: Duration) -> MediaFuture<Duration> {
            self.session.borrow_mut().position = position;
            self.told.borrow_mut().push(format!("seek {}", position.as_millis()));
            Box::pin(async move { Ok(position) })
        }

        fn set_audio(&self, volume: f64, _muted: bool) -> Result<(), MediaError> {
            self.told.borrow_mut().push(format!("volume {volume:.2}"));
            Ok(())
        }

        fn take_frame(&self) -> Result<Option<FrameLease>, MediaError> {
            Ok(None)
        }
    }

    struct Provider(Rc<Native>);

    impl MediaPlayerProvider for Provider {
        fn open(
            &self,
            _source: MediaSource,
            _id: u64,
            _generation: u64,
            _policy: PresentationPolicy,
        ) -> MediaFuture<Rc<dyn NativeMediaSession>> {
            let native: Rc<dyn NativeMediaSession> = self.0.clone();
            Box::pin(async move { Ok(native) })
        }
    }

    /// A video of ten seconds that is open, without a window: a player of the system needs a
    /// graphics device, which the tests have not.
    fn opened(is_looped: bool, rewinds: bool, cut: MediaCut) -> (Rc<ElementPlayer>, Rc<Native>) {
        let native = Rc::new(Native::default());
        *native.session.borrow_mut() = MediaPlaybackSession {
            state: MediaPlaybackState::Paused,
            duration: Some(Duration::from_secs(10)),
            seekable: true,
            ..MediaPlaybackSession::default()
        };
        let file = ShowMediaFile {
            name: "/ppt/media/media1.mp4".to_owned(),
            content_type: "video/mp4".to_owned(),
            data: vec![0; 4].into(),
            is_video: true,
            is_looped,
            volume: 0.5,
            cut,
            rewinds,
        };
        let player = MediaPlayer::new(Rc::new(Provider(Rc::clone(&native))));
        let this = Rc::new(ElementPlayer::new(Rc::new(|_| Err(MediaError::cancelled())), file));
        *this.player.borrow_mut() = Some(player.clone());
        Dispatcher::ui_thread().spawn_local(async move {
            let source = MediaSource::Resource {
                name: "a".into(),
                content_type: "video/mp4".into(),
                encoded: vec![0; 4].into(),
            };
            player.set_source(source).await.expect("the video opens");
        });
        settle();
        native.told();
        (this, native)
    }

    #[test]
    fn a_player_keeps_to_what_is_cut() {
        run(|| {
            let cut = MediaCut { start: 1_000.0, end: 2_000.0, fade_in: 1_000.0, fade_out: 1_000.0 };
            let (player, native) = opened(false, true, cut);
            let changes = Rc::new(Cell::new(0));
            let count = Rc::clone(&changes);
            let held = HeldPlayer(Rc::clone(&player));
            held.set_on_change(Rc::new(move || count.set(count.get() + 1)));
            held.play(Some(player.file.start()));
            settle();
            assert!(held.is_playing());
            assert_eq!(native.told()[..2], ["seek 1000", "play"]);
            assert!(native.go_to(&player, 1_500) && native.go_to(&player, 4_000) && native.go_to(&player, 7_500));
            assert_eq!(native.told(), ["volume 0.25", "volume 0.50", "volume 0.25"]);
            let before = changes.get();
            assert!(!native.go_to(&player, 8_000), "it ends where it was cut");
            settle();
            assert!(!held.is_playing() && changes.get() == before + 1);
            assert_eq!(native.told(), ["volume 0.00", "pause", "seek 1000"]);
            // It goes on from there.
            held.play(None);
            settle();
            assert!(held.is_playing() && native.told().contains(&"play".to_owned()));
            held.pause();
            assert!(!held.is_playing());
        });
    }

    #[test]
    fn a_player_starts_again_where_it_was_cut() {
        run(|| {
            let (player, native) = opened(true, false, MediaCut { start: 2_000.0, ..MediaCut::default() });
            let held = HeldPlayer(Rc::clone(&player));
            held.play(Some(player.file.start()));
            settle();
            assert!(native.go_to(&player, 9_000));
            native.told();
            native.session.borrow_mut().state = MediaPlaybackState::Ended;
            native.go_to(&player, 10_000);
            settle();
            assert!(held.is_playing());
            assert_eq!(native.told()[..2], ["seek 2000", "play"]);
            // What is stopped before it is at its start does not play.
            held.pause();
            native.told();
            held.play(Some(Duration::ZERO));
            held.pause();
            settle();
            assert!(!native.told().contains(&"play".to_owned()));
        });
    }
}
