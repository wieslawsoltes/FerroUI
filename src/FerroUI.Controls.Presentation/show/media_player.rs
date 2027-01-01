//! The sounds and videos of a show with the media players of FerroUI. The application gives the
//! one of its platform; see the crates `ferroui-media-video-*`.

use super::media::{ShowMedia, ShowMediaFile, ShowPlayer};
use ferroui_base::media::Stretch;
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::threading::Dispatcher;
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
        let element = MediaPlayerElement::new();
        element.set_is_hit_test_visible(false);
        element.set_are_transport_controls_enabled(false);
        element.set_stretch(Stretch::Fill);
        let player = Rc::new(ElementPlayer {
            element,
            factory: Rc::clone(&self.factory),
            file: file.clone(),
            player: RefCell::default(),
            is_opening: Cell::new(false),
            wanted: Cell::default(),
        });
        let weak = Rc::downgrade(&player);
        player
            .element
            .attached_to_visual_tree(move |_| {
                if let Some(player) = weak.upgrade() {
                    player.open();
                }
            })
            .detach();
        Some(player)
    }
}

struct ElementPlayer {
    element: Ref<MediaPlayerElement>,
    factory: Rc<MediaPlayerProviderFactory>,
    file: ShowMediaFile,
    player: RefCell<Option<MediaPlayer>>,
    is_opening: Cell<bool>,
    /// Whether it plays once it is open, and from where.
    wanted: Cell<(bool, Option<Duration>)>,
}

impl ElementPlayer {
    fn open(self: &Rc<Self>) {
        if self.is_opening.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        Dispatcher::ui_thread().spawn_local(async move {
            // A show goes on without what cannot be played.
            let _ = Self::open_in(&weak).await;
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
            options.looping = this.file.is_looped;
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
                this.play(from);
            }
        }
        Ok(())
    }

    fn opened(&self) -> Option<MediaPlayer> {
        let player = self.player.borrow().clone();
        player.filter(|player| {
            !matches!(player.playback_session().state, MediaPlaybackState::Closed | MediaPlaybackState::Opening)
        })
    }
}

impl ShowPlayer for ElementPlayer {
    fn control(&self) -> Option<Ref<Control>> {
        Some(self.element.clone().upcast())
    }

    fn play(&self, from: Option<Duration>) {
        self.wanted.set((true, from));
        let Some(player) = self.opened() else { return };
        Dispatcher::ui_thread().spawn_local(async move {
            if let Some(from) = from {
                let _ = player.seek(from).await;
            }
            let _ = player.play().await;
        });
    }

    fn pause(&self) {
        self.wanted.set((false, None));
        if let Some(player) = self.opened() {
            let _ = player.pause();
        }
    }

    fn is_playing(&self) -> bool {
        let state = self.opened().map(|player| player.playback_session().state);
        match state {
            Some(state) => matches!(state, MediaPlaybackState::Playing | MediaPlaybackState::Buffering),
            None => self.wanted.get().0,
        }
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
