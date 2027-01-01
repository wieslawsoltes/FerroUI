//! New presentations, and ones from files.

use super::{action, heading, stack, text, Context, Page};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Button, Control, StackPanel, ToolTip};
use ferroui_controls_office::{TileGallery, TileLabels};
use ferroui_controls_presentation::{slide_tile, EditorCommand};
use ferroui_presentation::model::{Design, Presentation, SheetRef};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The designs that a presentation can begin with.
pub(super) struct NewPage {
    context: Context,
    gallery: Ref<TileGallery>,
    is_filled: Cell<bool>,
}

/// A new presentation. The first design is the plain one.
fn build(design: usize) -> Presentation {
    Design::all().get(design).filter(|_| design > 0).map_or_else(Presentation::new, |design| design.build())
}

impl NewPage {
    pub fn new(context: &Context) -> (Rc<Self>, Ref<Control>) {
        let gallery = TileGallery::new();
        gallery.set_tile_size(212.0, 124.0);
        gallery.set_tile_spacing(10.0);
        gallery.set_labels(TileLabels::Below(24.0));
        let weak = context.clone();
        gallery
            .picked(move |index| {
                let session = Rc::clone(&weak.session);
                weak.leave(|editor| {
                    editor.leave(move || {
                        session.open(build(index), None);
                    });
                });
            })
            .detach();
        let content = gallery.clone().upcast();
        (Rc::new(Self { context: context.clone(), gallery, is_filled: Cell::new(false) }), content)
    }
}

impl Page for NewPage {
    fn show(&self) {
        if self.is_filled.replace(true) {
            return;
        }
        let renderer = self.context.session.renderer();
        let tile = |(index, design): (usize, &Design)| {
            let name = if index == 0 { "Blank Presentation" } else { design.name };
            slide_tile(&renderer, name, move || Some((build(index), SheetRef::Slide(0))))
        };
        self.gallery.set_tiles(Design::all().iter().enumerate().map(tile).collect());
    }
}

/// The most files that are remembered.
const RECENT: usize = 25;

/// A file of this computer, and the ones that were opened last.
pub(super) struct OpenPage {
    context: Context,
    list: Ref<StackPanel>,
    files: RefCell<Vec<PathBuf>>,
    /// The file that the list is kept in.
    store: RefCell<Option<PathBuf>>,
}

impl OpenPage {
    pub fn new(context: &Context) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        let browse = context.clone();
        content.children().add(action(
            "Open",
            "Browse",
            "Opens a presentation or a template of this computer.",
            move || {
                browse.run(EditorCommand::Open);
            },
        ));
        content.children().add(heading("Recent"));
        let list = stack(Orientation::Vertical, 2.0);
        content.children().add(list.clone());
        let (files, store) = (RefCell::default(), RefCell::default());
        (Rc::new(Self { context: context.clone(), list, files, store }), content.upcast())
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.files.borrow().clone()
    }

    pub fn keep(&self, path: &Path) {
        let known = std::fs::read_to_string(path).unwrap_or_default();
        let mut files = self.files.borrow_mut();
        for line in known.lines().filter(|line| !line.is_empty()).map(PathBuf::from) {
            if !files.contains(&line) {
                files.push(line);
            }
        }
        files.truncate(RECENT);
        *self.store.borrow_mut() = Some(path.to_owned());
    }

    pub fn remember(&self, path: PathBuf) {
        // The list is read by the next run, which can start in another folder.
        let path = std::path::absolute(&path).unwrap_or(path);
        let mut files = self.files.borrow_mut();
        if files.first() == Some(&path) {
            return;
        }
        files.retain(|known| *known != path);
        files.insert(0, path);
        files.truncate(RECENT);
        let Some(store) = &*self.store.borrow() else { return };
        let lines: Vec<String> =
            files.iter().filter_map(|file| file.to_str()).map(|file| format!("{file}\n")).collect();
        let write = || {
            store.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            std::fs::write(store, lines.concat())
        };
        if let Err(error) = write() {
            eprintln!("The list of the last files cannot be kept in {}: {error}", store.display());
        }
    }

    fn row(&self, path: &Path) -> Ref<Button> {
        let lines = stack(Orientation::Vertical, 1.0);
        let name = text(&path.file_name().unwrap_or_default().to_string_lossy());
        name.set_font_weight(FontWeight::SemiBold);
        lines.children().add(name);
        let folder = text(&path.parent().unwrap_or(Path::new("")).to_string_lossy());
        folder.set_font_size(12.0);
        folder.set_text_wrapping(TextWrapping::NoWrap);
        folder.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        folder.set_max_width(520.0);
        lines.children().add(folder);
        let button = Button::new();
        button.set_content(Some(Control::boxed(&lines)));
        button.set_min_width(440.0);
        button.set_padding(Thickness::new(14.0, 6.0, 14.0, 6.0));
        button.set_horizontal_content_alignment(HorizontalAlignment::Left);
        ToolTip::set_tip(&button, Some(Rc::new(path.to_string_lossy().into_owned())));
        let (context, path) = (self.context.clone(), path.to_owned());
        button.click(move |_, _| {
            context.leave(|editor| {
                editor.open_path(&path);
            });
        });
        button
    }
}

impl Page for OpenPage {
    fn show(&self) {
        self.list.children().clear();
        for file in self.files.borrow().iter().filter(|file| file.exists()) {
            self.list.children().add(self.row(file));
        }
        if self.list.children().count() == 0 {
            self.list.children().add(text("Presentations that you open are listed here."));
        }
    }
}
