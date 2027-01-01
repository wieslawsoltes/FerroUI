//! Files of this computer.

use super::{action, heading, stack, text, Context, Page};
use crate::File;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Button, Control, StackPanel, ToolTip};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The most files that are remembered.
const RECENT: usize = 25;

/// A file of this computer, and the ones that were opened last.
pub struct OpenPage<H: File> {
    context: Context<H>,
    list: Ref<StackPanel>,
    files: RefCell<Vec<PathBuf>>,
    /// The file that the list is kept in.
    store: RefCell<Option<PathBuf>>,
}

impl<H: File> OpenPage<H> {
    pub fn new(context: &Context<H>) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        let browse = context.clone();
        let about = format!("Opens a {} or a template of this computer.", H::KIND);
        content
            .children()
            .add(action("Open", "Browse", &about, move || {
                browse.run(H::OPEN)
            }));
        content.children().add(heading("Recent"));
        let list = stack(Orientation::Vertical, 2.0);
        content.children().add(list.clone());
        let this = Self {
            context: context.clone(),
            list,
            files: RefCell::default(),
            store: RefCell::default(),
        };
        (Rc::new(this), content.upcast())
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.files.borrow().clone()
    }

    pub fn keep(&self, path: &Path) {
        let known = std::fs::read_to_string(path).unwrap_or_default();
        let mut files = self.files.borrow_mut();
        let lines = known.lines().filter(|line| !line.is_empty());
        for line in lines.map(PathBuf::from) {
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
        let Some(store) = &*self.store.borrow() else {
            return;
        };
        let lines: Vec<String> = files
            .iter()
            .filter_map(|file| file.to_str())
            .map(|file| format!("{file}\n"))
            .collect();
        let write = || {
            store.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            std::fs::write(store, lines.concat())
        };
        if let Err(error) = write() {
            let store = store.display();
            eprintln!("The list of the last files cannot be kept in {store}: {error}");
        }
    }

    fn row(&self, path: &Path) -> Ref<Button> {
        let lines = stack(Orientation::Vertical, 1.0);
        let name = text(&path.file_name().unwrap_or_default().to_string_lossy());
        name.set_font_weight(FontWeight::SemiBold);
        lines.children().add(name);
        let folder = path.parent().unwrap_or(Path::new("")).to_string_lossy();
        let folder = text(&folder);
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
        let tip = path.to_string_lossy().into_owned();
        ToolTip::set_tip(&button, Some(Rc::new(tip)));
        let (context, path) = (self.context.clone(), path.to_owned());
        button.click(move |_, _| context.leave(|host| host.open_path(&path)));
        button
    }
}

impl<H: File> Page for OpenPage<H> {
    fn show(&self) {
        self.list.children().clear();
        for file in self.files.borrow().iter().filter(|file| file.exists()) {
            self.list.children().add(self.row(file));
        }
        if self.list.children().count() == 0 {
            let about = "The files that you open are listed here.";
            self.list.children().add(text(about));
        }
    }
}
