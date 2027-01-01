//! The pane for equations: what one is built of, and how the one with the caret is shown.

use super::{flat_button, tools, Pane};
use crate::dialogs::form::{Choice, View};
use crate::equations::equation_tiles;
use crate::session::SessionChange;
use crate::WordCommand;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::Color;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Dock, ScrollViewer};
use ferroui_controls_office::{
    equation_structures, equation_symbols, known_equations, EquationGroup, EquationItem,
    TileGallery,
};
use ferroui_word_layout::equations::Alphabet;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the gallery shows.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Structures,
    Equations,
    /// A group of signs.
    Signs(usize),
}

struct Tools {
    pane: Weak<Pane>,
    which: Choice<Shown>,
    alphabet: Choice<Option<Alphabet>>,
    gallery: Ref<TileGallery>,
    items: RefCell<Vec<EquationItem>>,
    /// What the gallery was made for.
    known: Cell<Option<(Shown, bool)>>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let signs = equation_symbols();
    let mut groups = vec![
        (Shown::Structures, "Structures"),
        (Shown::Equations, "Equations"),
    ];
    let names = signs.iter().enumerate();
    groups.extend(names.map(|(index, group)| (Shown::Signs(index), group.name)));
    let which = form.choice(&groups, Some(&Shown::Structures));
    AutomationProperties::set_name(&which.view(), Some("What to insert"));
    let alphabet = form.choice(
        &[
            (None, "Usual letters"),
            (Some(Alphabet::Script), "Script"),
            (Some(Alphabet::Fraktur), "Fraktur"),
            (Some(Alphabet::DoubleStruck), "Double-struck"),
            (Some(Alphabet::SansSerif), "Sans serif"),
            (Some(Alphabet::Monospace), "Monospace"),
        ],
        Some(&None),
    );
    AutomationProperties::set_name(&alphabet.view(), Some("Alphabet of the letters"));
    let edge = |view: View, above: f64| {
        view.set_margin(Thickness::new(10.0, above, 10.0, 4.0));
        view
    };
    let new = flat_button("New Equation", "Insert an equation at the caret");
    new.set_horizontal_alignment(HorizontalAlignment::Left);
    let weak = Rc::downgrade(pane);
    new.click(move |_, _| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.canvas().focus();
            editor.run(WordCommand::InsertEquation);
        }
    });
    pane.add(Dock::Top, edge(new.upcast(), 0.0));
    let shape = tools(
        pane,
        &[
            ("𝑥/𝑦", WordCommand::EquationLinear),
            ("½", WordCommand::EquationProfessional),
            ("↵", WordCommand::EquationDisplay),
            ("abc", WordCommand::EquationText),
            ("B", WordCommand::Bold),
            ("I", WordCommand::Italic),
        ],
    );
    pane.add(Dock::Top, edge(shape, 0.0));
    pane.add(Dock::Top, edge(alphabet.view(), 2.0));
    pane.add(Dock::Top, edge(which.view(), 2.0));
    let gallery = TileGallery::new();
    AutomationProperties::set_name(&gallery, Some("Parts of equations"));
    let content: View = gallery.clone().upcast();
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Rc::new(content)));
    // The focus stays in the text, where what is chosen goes.
    pane.fill(edge(scroll.upcast(), 4.0));

    let this = Rc::new(Tools {
        pane: Rc::downgrade(pane),
        which,
        alphabet,
        gallery: gallery.clone(),
        items: RefCell::default(),
        known: Cell::new(None),
    });
    let weak = Rc::downgrade(&this);
    gallery
        .picked(move |index| {
            if let Some(this) = weak.upgrade() {
                this.insert(index);
            }
        })
        .detach();
    let weak = Rc::downgrade(&this);
    let last = Cell::new(Some(None));
    form.on_change(move || {
        let Some(this) = weak.upgrade() else { return };
        this.show();
        let now = this.alphabet.get();
        if last.replace(now) != now {
            let editor = this.pane.upgrade().and_then(|pane| pane.editor());
            if let (Some(editor), Some(alphabet)) = (editor, now) {
                editor.canvas().set_alphabet(alphabet);
                editor.canvas().focus();
            }
        }
    });
    pane.on_update(move |_: SessionChange| this.show());
}

impl Tools {
    fn show(&self) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        let Some(editor) = pane.editor() else { return };
        let is_dark = editor.actual_theme_variant() == Some(ThemeVariant::dark());
        let Some(which) = self.which.get() else {
            return;
        };
        if self.known.replace(Some((which, is_dark))) == Some((which, is_dark)) {
            return;
        }
        let (groups, size, columns): (Vec<EquationGroup>, _, _) = match which {
            Shown::Structures => (equation_structures(), (52.0, 46.0), 4),
            Shown::Equations => (vec![known_equations()], (216.0, 56.0), 1),
            Shown::Signs(index) => {
                let groups = equation_symbols().into_iter().skip(index).take(1);
                (groups.collect(), (30.0, 30.0), 7)
            }
        };
        let color = if is_dark {
            Color::from_rgb(0xF0, 0xF0, 0xF0)
        } else {
            Color::from_rgb(0x20, 0x20, 0x20)
        };
        self.gallery.set_tile_size(size.0, size.1);
        self.gallery.set_columns(columns);
        let session = &pane.form.session;
        let tiles = groups
            .iter()
            .map(|group| equation_tiles(group, session, color));
        self.gallery.set_groups(tiles.collect());
        *self.items.borrow_mut() = groups.into_iter().flat_map(|group| group.items).collect();
    }

    fn insert(&self, index: usize) {
        let item = self.items.borrow().get(index).cloned();
        let editor = self.pane.upgrade().and_then(|pane| pane.editor());
        if let Some((item, editor)) = item.zip(editor) {
            editor.canvas().insert_equation_item(&item);
            editor.canvas().focus();
        }
    }
}
