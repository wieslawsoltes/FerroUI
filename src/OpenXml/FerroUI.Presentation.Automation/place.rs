//! Where objects are in the presentation: macros keep them while slides are moved and shapes are
//! changed, so they have numbers and not places in lists.

use crate::powerpoint::failed;
use crate::{Deck, PowerPoint};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::theme::Theme;
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::{Presentation, Sheet, SheetContext, SheetRef};
use ferroui_visualbasic_runtime::{Fault, Outcome};
use std::rc::Rc;
use std::sync::Arc;

/// A presentation.
#[derive(Clone)]
pub(crate) struct DeckPlace {
    pub app: PowerPoint,
    pub deck: Rc<dyn Deck>,
}

/// A sheet of a presentation, wherever it is now.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SheetKey {
    /// A slide by its number, which stays the same.
    Slide(u32),
    Notes(u32),
    /// A layout or a master by its part.
    Layout(Arc<str>),
    Master(Arc<str>),
    NotesMaster,
    HandoutMaster,
}

#[derive(Clone)]
pub(crate) struct SheetPlace {
    pub deck: DeckPlace,
    pub key: SheetKey,
}

fn gone(what: &str) -> Fault {
    failed(format_args!("{what} (unknown member) : Object does not exist."))
}

impl SheetKey {
    /// Where the sheet is now.
    pub fn find(&self, document: &Presentation) -> Option<SheetRef> {
        Some(match self {
            Self::Slide(id) => SheetRef::Slide(document.index_of(*id)?),
            Self::Notes(id) => SheetRef::Notes(document.index_of(*id)?),
            Self::Master(uri) => {
                let is_it = |master: &usize| document.master(*master).is_some_and(|sheet| sheet.uri == *uri);
                SheetRef::Master((0..document.master_count()).find(is_it)?)
            }
            Self::Layout(uri) => {
                let is_it = |view: &SheetRef| {
                    matches!(view, SheetRef::Layout(..)) && document.sheet(*view).is_some_and(|sheet| sheet.uri == *uri)
                };
                document.master_views().into_iter().find(is_it)?
            }
            Self::NotesMaster => SheetRef::NotesMaster,
            Self::HandoutMaster => SheetRef::HandoutMaster,
        })
    }

    /// The key of a sheet.
    pub fn of(document: &Presentation, view: SheetRef) -> Option<Self> {
        Some(match view {
            SheetRef::Slide(index) => Self::Slide(document.slide_id(index)?),
            SheetRef::Notes(index) => Self::Notes(document.slide_id(index)?),
            SheetRef::Master(index) => Self::Master(document.master(index)?.uri.clone()),
            SheetRef::Layout(..) => Self::Layout(document.sheet(view)?.uri.clone()),
            SheetRef::NotesMaster => Self::NotesMaster,
            SheetRef::HandoutMaster => Self::HandoutMaster,
        })
    }
}

impl DeckPlace {
    pub fn is(&self, other: &Self) -> bool {
        self.deck.id() == other.deck.id()
    }

    pub fn sheet(&self, key: SheetKey) -> SheetPlace {
        SheetPlace { deck: self.clone(), key }
    }

    /// Gives the editor to `work`, which changes nothing of the presentation.
    pub fn editor<T>(&self, work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        let (mut work, mut result) = (Some(work), None);
        self.deck.with(&mut |editor| {
            if let Some(work) = work.take() {
                result = Some(work(editor));
            }
        });
        result.ok_or_else(|| gone("Presentation"))
    }

    pub fn read<T>(&self, read: impl FnOnce(&Presentation) -> T) -> Outcome<T> {
        self.editor(|editor| read(editor.document()))
    }

    /// Changes something with the commands of the editor, in the open step.
    pub fn edit<T>(&self, work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        self.editor(|editor| {
            self.app.open_step(&self.deck, editor);
            work(editor)
        })
    }

    /// Changes the document itself.
    pub fn change<T>(&self, change: impl FnOnce(&mut Presentation) -> Outcome<T>) -> Outcome<T> {
        self.edit(|editor| {
            let mut result = Err(Fault::error(5));
            editor.change_document("Macro", |document| {
                result = change(document);
                result.is_ok()
            });
            result
        })?
    }

    pub fn slide_count(&self) -> Outcome<usize> {
        self.read(Presentation::slide_count)
    }

    /// The theme and the colors of the first master, which are those of the presentation.
    pub fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        let key = self.read(|document| SheetKey::of(document, SheetRef::Master(0)))?;
        let context = self.sheet(key.ok_or_else(|| gone("Master"))?).context()?;
        Ok((Rc::new(Theme::clone(&context.theme)), context.colors.clone()))
    }

    /// The key of a slide, from 0.
    pub fn slide_key(&self, slide: usize) -> Outcome<SheetKey> {
        self.read(|document| document.slide_id(slide))?.map(SheetKey::Slide).ok_or_else(|| gone("Slide"))
    }
}

impl SheetPlace {
    pub fn app(&self) -> &PowerPoint {
        &self.deck.app
    }

    pub fn is(&self, other: &Self) -> bool {
        self.key == other.key && self.deck.is(&other.deck)
    }

    fn gone(&self) -> Fault {
        gone(match self.key {
            SheetKey::Slide(_) | SheetKey::Notes(_) => "Slide",
            SheetKey::Layout(_) => "CustomLayout",
            _ => "Master",
        })
    }

    pub fn find(&self, document: &Presentation) -> Outcome<SheetRef> {
        self.key.find(document).ok_or_else(|| self.gone())
    }

    /// Where the sheet is now.
    pub fn view(&self) -> Outcome<SheetRef> {
        self.deck.read(|document| self.find(document))?
    }

    /// The place of the slide from 0, also of the one that a page of notes belongs to.
    pub fn slide(&self) -> Outcome<usize> {
        match self.view()? {
            SheetRef::Slide(index) | SheetRef::Notes(index) => Ok(index),
            _ => Err(crate::powerpoint::only_for("a slide")),
        }
    }

    pub fn get(&self) -> Outcome<Arc<Sheet>> {
        self.deck.read(|document| document.sheet(self.find(document)?).ok_or_else(|| self.gone()))?
    }

    /// The sheet with those it is based on.
    pub fn context(&self) -> Outcome<SheetContext> {
        self.deck.read(|document| {
            let sheet = document.sheet(self.find(document)?).ok_or_else(|| self.gone())?;
            Ok(document.context(&sheet))
        })?
    }

    pub fn change<T>(&self, change: impl FnOnce(&mut Sheet) -> T) -> Outcome<T> {
        self.deck.change(|document| {
            let view = self.find(document)?;
            document.change_sheet(view, change).ok_or_else(|| self.gone())
        })
    }

    /// Runs commands of the editor on this sheet with something selected. The user sees and has
    /// selected the same as before then.
    pub fn with_selection<T>(&self, selection: Selection, work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        self.deck.edit(|editor| {
            let view = self.find(editor.document())?;
            Ok(editor.on_sheet(view, selection, work))
        })?
    }

    /// The same with shapes selected.
    pub fn with_selected<T>(&self, shapes: &[u32], work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        self.with_selection(Selection::shapes(shapes.to_vec()), work)
    }

    /// Reads something that only the editor knows, such as where a text is, and changes nothing.
    pub fn look<T>(&self, work: impl FnOnce(&mut Editor) -> T) -> Outcome<T> {
        self.deck.editor(|editor| {
            let view = self.find(editor.document())?;
            Ok(editor.on_sheet(view, Selection::default(), work))
        })?
    }
}
