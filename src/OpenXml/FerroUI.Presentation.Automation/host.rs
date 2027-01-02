//! What the object model needs from the application that shows the presentations.

use ferroui_geometry::Size;
use ferroui_presentation::edit::{Clip, Editor, MediaFile};
use ferroui_presentation::model::{FileKind, SheetRef};
use ferroui_visualbasic_host::{Macros, PropertyStore};
use ferroui_visualbasic_runtime::Environment;
use std::rc::Rc;
use std::sync::Arc;

/// An application with presentations: an editor, or a program without a window.
pub trait Host {
    /// The open presentations, in the order they were opened.
    fn decks(&self) -> Vec<Rc<dyn Deck>>;

    /// The presentation that the user works with.
    fn active_deck(&self) -> Option<Rc<dyn Deck>> {
        self.decks().into_iter().next_back()
    }

    /// Shows another presentation.
    fn activate(&self, _deck: &dyn Deck) {}

    /// Makes a new presentation without slides, which is the active one then if it has a window.
    fn create_deck(&self, _has_window: bool) -> Result<Rc<dyn Deck>, String> {
        Err("A new presentation is not possible here.".into())
    }

    /// Opens a file, which is the active presentation then if it has a window.
    fn open_deck(&self, _request: &OpenRequest) -> Result<Rc<dyn Deck>, String> {
        Err("Opening a presentation is not possible here.".into())
    }

    /// What macros can use of the world beside the presentations.
    fn environment(&self) -> Rc<dyn Environment>;

    /// The application looks in another way than before.
    fn changed(&self, _what: &Appearance) {}

    /// The project of a presentation has another program, or may run now.
    fn macros_changed(&self, _deck: u64) {}

    /// What the editor needs of a file with a sound or a video; `None` for files of other kinds.
    fn media_file(&self, data: Arc<[u8]>, extension: &str) -> Option<MediaFile> {
        media_file(data, extension)
    }

    /// What was copied as a PNG file, and its size in units.
    fn picture_of(&self, _clip: &Clip) -> Option<(Arc<[u8]>, Size)> {
        None
    }

    /// The length of a sound or of a video in milliseconds.
    fn media_length(&self, _data: &[u8]) -> Option<f64> {
        None
    }

    /// The name of the user, for comments.
    fn user_name(&self) -> String {
        "User".into()
    }

    /// Closes the application, when the macro is over.
    fn quit(&self) {}
}

/// How a macro wants the application to be.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Appearance {
    /// The title of the window, where it is not that of the application.
    pub caption: Option<String>,
    pub is_visible: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { caption: None, is_visible: true }
    }
}

/// `Presentations.Open`
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct OpenRequest {
    pub path: String,
    pub is_read_only: bool,
    /// The presentation is a new one that begins as a copy of the file.
    pub is_untitled: bool,
    pub has_no_window: bool,
}

/// `Presentation.Save`, `SaveAs` and `SaveCopyAs`
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct SaveRequest {
    /// Another file than the one the presentation has.
    pub path: Option<String>,
    /// A number of `PpSaveAsFileType`.
    pub format: Option<i32>,
    /// The presentation keeps its own file.
    pub is_copy: bool,
}

/// The kinds of files with slides by their numbers of `PpSaveAsFileType`, and whether they have macros.
const FORMATS: [(i32, FileKind, bool); 7] = [
    (24, FileKind::Presentation, false),
    (25, FileKind::Presentation, true),
    (26, FileKind::Template, false),
    (27, FileKind::Template, true),
    (28, FileKind::Show, false),
    (29, FileKind::Show, true),
    (11, FileKind::Presentation, false),
];

impl SaveRequest {
    /// What kind of file with slides a file of this name becomes, and whether it has macros; `None` for
    /// files of other kinds, such as pictures.
    pub fn file_kind(&self, name: &str) -> Option<(FileKind, bool)> {
        let format = self.format.filter(|format| *format != 11);
        match format {
            Some(format) => FORMATS.iter().find(|known| known.0 == format).map(|known| (known.1, known.2)),
            None => FileKind::of_extension(name.rsplit_once('.')?.1),
        }
    }

    /// The extension that a name without one gets.
    pub(crate) fn extension(&self) -> &'static str {
        match self.format {
            Some(32) => "pdf",
            Some(40 | 16) => "gif",
            Some(17) => "jpg",
            Some(18) => "png",
            Some(37) => "wmv",
            Some(39) => "mp4",
            Some(31) => "thmx",
            Some(6) => "rtf",
            _ => {
                let (kind, with_macros) = self.file_kind("").unwrap_or_default();
                kind.extension(with_macros)
            }
        }
    }
}

/// A slide as a picture: `Slide.Export`
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PictureRequest {
    pub path: String,
    /// The kind of picture, such as `PNG`.
    pub filter: String,
    /// The slide from 0.
    pub slide: usize,
    /// The size in pixels, where it is not the usual one.
    pub size: Option<(u32, u32)>,
}

/// A shape as a picture: `Shape.Export`
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ShapePictureRequest {
    pub path: String,
    /// The kind of picture, such as `PNG`.
    pub filter: String,
    pub sheet: SheetRef,
    pub shape: u32,
    /// The size in pixels, where it is not the usual one.
    pub size: Option<(u32, u32)>,
}

/// What a show has: `SlideShowSettings.Run`
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ShowRequest {
    /// The slide from 0 that it begins with.
    pub start: usize,
}

/// What is printed: `Presentation.PrintOut`
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PrintRequest {
    /// The slides from 0.
    pub slides: Vec<usize>,
    pub copies: u32,
    pub is_collated: bool,
    /// A number of `PpPrintOutputType`.
    pub output: i32,
    /// A file to print to.
    pub path: Option<String>,
}

/// A show as a film: `Presentation.CreateVideo`
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct VideoRequest {
    pub path: String,
    /// Slides stay as long as in the show, where that is known.
    pub uses_timings: bool,
    /// How many seconds other slides stay.
    pub seconds: f64,
    /// The height in pixels.
    pub height: u32,
    pub frames_per_second: u32,
    /// From 1 to 100.
    pub quality: u32,
}

/// How far a film is: `Presentation.CreateVideoStatus`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoStatus {
    #[default]
    None,
    InProgress,
    Queued,
    Done,
    Failed,
}

/// An open presentation.
pub trait Deck {
    /// A number that no other presentation has while the program runs.
    fn id(&self) -> u64;

    /// The name of its file, or one such as `Presentation1`.
    fn name(&self) -> String;

    /// The folder of its file; empty for one that has no file yet.
    fn folder(&self) -> String {
        String::new()
    }

    fn is_read_only(&self) -> bool {
        false
    }

    /// Whether it has a window.
    fn has_window(&self) -> bool {
        true
    }

    /// Gives the presentation to `work`. What is done with it is a part of the open step of the
    /// editor.
    fn with(&self, work: &mut dyn FnMut(&mut Editor));

    /// The macros of the presentation.
    fn macros(&self) -> Option<Rc<Macros>> {
        None
    }

    fn save(&self, _request: &SaveRequest) -> Result<(), String> {
        Err("Saving is not possible here.".into())
    }

    /// Closes the presentation without a question.
    fn close(&self) -> Result<(), String> {
        Err("Closing a presentation is not possible here.".into())
    }

    /// The properties of the file, such as its title: the ones of Office, or the user's own.
    fn properties(&self, _is_custom: bool) -> Option<Rc<dyn PropertyStore>> {
        None
    }

    /// Writes a slide as a picture.
    fn export_picture(&self, _request: &PictureRequest) -> Result<(), String> {
        Err("Writing pictures is not possible here.".into())
    }

    /// Writes a shape as a picture.
    fn export_shape(&self, _request: &ShapePictureRequest) -> Result<(), String> {
        Err("Writing pictures is not possible here.".into())
    }

    /// Opens the file that is embedded in a shape of a slide, for the user.
    fn open_object(&self, _slide: usize, _shape: u32) -> Result<(), String> {
        Err("Opening an embedded file is not possible here.".into())
    }

    /// Writes slides, from 0, as a PDF file.
    fn export(&self, _path: &str, _slides: &[usize]) -> Result<(), String> {
        Err("Writing PDF files is not possible here.".into())
    }

    /// Begins to write a film, which can go on after the macro.
    fn create_video(&self, _request: &VideoRequest) -> Result<(), String> {
        Err("Writing videos is not possible here.".into())
    }

    fn video_status(&self) -> VideoStatus {
        VideoStatus::None
    }

    fn print(&self, _request: &PrintRequest) -> Result<(), String> {
        Err("Printing is not possible here.".into())
    }

    /// Begins a show.
    fn start_show(&self, _request: &ShowRequest) -> Result<(), String> {
        Err("A show is not possible here.".into())
    }

    /// The show of the presentation that runs now.
    fn show(&self) -> Option<Rc<dyn Show>> {
        None
    }

    /// The view of its window as a number of `PpViewType`.
    fn view_type(&self) -> i32 {
        9
    }

    fn set_view_type(&self, _view: i32) -> Result<(), String> {
        Err("There is no window.".into())
    }

    /// How large the slide is shown, in percent.
    fn zoom(&self) -> f64 {
        100.0
    }

    /// Another size of the slide; `None` makes it fit.
    fn set_zoom(&self, _percent: Option<f64>) {}

    /// Opens an address, such as that of a web page or of another file.
    fn follow(&self, _address: &str) -> Result<(), String> {
        Err("Opening an address is not possible here.".into())
    }
}

/// What a show does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowState {
    #[default]
    Running,
    Paused,
    Black,
    White,
    /// Behind the last slide.
    Done,
}

/// A show that runs.
pub trait Show {
    /// The slide that is shown, from 0; `None` behind the last one.
    fn slide(&self) -> Option<usize>;

    /// The place of the slide in the show, from 1.
    fn position(&self) -> usize;

    fn next(&self);

    fn previous(&self);

    fn first(&self);

    fn last(&self);

    /// Shows a slide, from 0. Its animations begin anew if `resets`.
    fn go_to(&self, slide: usize, resets: bool);

    fn exit(&self);

    fn state(&self) -> ShowState {
        ShowState::Running
    }

    fn set_state(&self, _state: ShowState) {}

    /// How many clicks the slide needs, and how many of them were there.
    fn clicks(&self) -> (usize, usize) {
        (0, 0)
    }

    /// Goes to the state after so many clicks.
    fn go_to_click(&self, _click: usize) {}

    /// The seconds since the slide was shown, and since the show began.
    fn elapsed(&self) -> (f64, f64) {
        (0.0, 0.0)
    }

    fn reset_time(&self) {}

    /// The slide before the one that is shown, from 0.
    fn last_viewed(&self) -> Option<usize> {
        None
    }

    /// A number of `PpSlideShowPointerType`.
    fn pointer(&self) -> i32 {
        1
    }

    fn set_pointer(&self, _pointer: i32) {}

    /// Removes what was drawn on the slide.
    fn erase(&self) {}

    /// Goes to a custom show.
    fn go_to_show(&self, _name: &str) -> Result<(), String> {
        Err("There is no custom show with this name.".into())
    }
}

/// A picture of one clear point, as a PNG file: what is seen of a sound that an application has no
/// better picture for.
const CLEAR: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0bIDATx\xdac`\x00\x02\x00\x00\x05\x00\x01\xe9\xfa\xdc\xd8\x00\x00\x00\x00IEND\xaeB`\x82";

/// A sound or a video without a picture of its own.
fn media_file(data: Arc<[u8]>, extension: &str) -> Option<MediaFile> {
    let (content_type, is_video) = match extension {
        "mp3" => ("audio/mpeg", false),
        "m4a" | "aac" => ("audio/mp4", false),
        "wav" => ("audio/wav", false),
        "wma" => ("audio/x-ms-wma", false),
        "mid" | "midi" => ("audio/mid", false),
        "mp4" | "m4v" => ("video/mp4", true),
        "mov" => ("video/quicktime", true),
        "avi" => ("video/avi", true),
        "wmv" => ("video/x-ms-wmv", true),
        "mpg" | "mpeg" => ("video/mpeg", true),
        "webm" => ("video/webm", true),
        _ => return None,
    };
    let size = if is_video { Size::new(640.0, 360.0) } else { Size::new(64.0, 64.0) };
    let (extension, content_type) = (extension.to_owned(), content_type.to_owned());
    Some(MediaFile { data, extension, content_type, is_video, size, poster: CLEAR.into() })
}
