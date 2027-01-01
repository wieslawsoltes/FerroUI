//! A gallery in a flyout: its tiles, what they do, and the commands under them.

use crate::commands::EditorCommand;
use crate::editor::{EditorStatus, PresentationEditor};
use crate::session::PresentationSession;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Control, ScrollViewer, Separator, StackPanel};
use ferroui_controls_office::{flyout_row, ColorPalette, DrawTile, OfficeIcon, PaletteColor, Tile, TileGallery};
use ferroui_controls_office::{TileGroup, TileLabels};
use ferroui_presentation::edit::Editor;
use std::rc::Rc;

/// How high a gallery gets before it scrolls.
const MAX_HEIGHT: f64 = 440.0;

/// An edit that can be shown before it is made.
pub(super) type Run = Rc<dyn Fn(&mut Editor)>;

/// Gives something a color.
type SetColor = Rc<dyn Fn(&mut Editor, PaletteColor)>;

/// What a row does, or a gallery when something was chosen.
pub(super) type Act = Rc<dyn Fn(&PresentationEditor)>;

/// Something a gallery offers.
pub(super) struct Choice {
    pub name: String,
    pub draw: DrawTile,
    pub run: Run,
}

impl Choice {
    pub fn new(name: impl Into<String>, draw: DrawTile, run: impl Fn(&mut Editor) + 'static) -> Self {
        Self { name: name.into(), draw, run: Rc::new(run) }
    }
}

/// Choices that belong together, under a title.
pub(super) struct Part {
    pub title: String,
    pub choices: Vec<Choice>,
}

/// Something under the tiles.
pub(super) enum Row {
    Command(EditorCommand),
    /// A text, an icon, whether it can be used, and what it does.
    Other(String, &'static str, bool, Act),
}

pub(super) struct Gallery {
    pub parts: Vec<Part>,
    /// The size of a tile, without its label.
    pub tile: (f64, f64),
    pub columns: i32,
    pub spacing: f64,
    pub labels: TileLabels,
    pub selected: Option<usize>,
    /// Whether the slide shows what the tile under the pointer would do.
    pub previews: bool,
    /// What the editor does after a choice was made.
    pub after: Option<Act>,
    pub rows: Vec<Row>,
}

impl Gallery {
    pub fn new(tile: (f64, f64), columns: i32) -> Self {
        Self {
            parts: Vec::new(),
            tile,
            columns,
            spacing: 4.0,
            labels: TileLabels::None,
            selected: None,
            previews: true,
            after: None,
            rows: Vec::new(),
        }
    }

    pub fn part(mut self, title: impl Into<String>, choices: Vec<Choice>) -> Self {
        self.parts.push(Part { title: title.into(), choices });
        self
    }

    pub fn labels(mut self, labels: TileLabels) -> Self {
        self.labels = labels;
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn rows(mut self, commands: &[EditorCommand]) -> Self {
        self.rows.extend(commands.iter().copied().map(Row::Command));
        self
    }

    pub fn commands(&self) -> Vec<EditorCommand> {
        let command = |row: &Row| match row {
            Row::Command(command) => Some(*command),
            _ => None,
        };
        self.rows.iter().filter_map(command).collect()
    }

    pub fn row(
        mut self,
        text: &str,
        icon: &'static str,
        is_enabled: bool,
        run: impl Fn(&PresentationEditor) + 'static,
    ) -> Self {
        self.rows.push(Row::Other(text.to_owned(), icon, is_enabled, Rc::new(run)));
        self
    }

    pub fn after(mut self, run: impl Fn(&PresentationEditor) + 'static) -> Self {
        self.after = Some(Rc::new(run));
        self
    }

    pub fn without_preview(mut self) -> Self {
        self.previews = false;
        self
    }

    /// The control of the gallery. `done` closes what it is in.
    pub fn control(self, editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Ref<Control> {
        let (columns, spacing) = (self.columns, self.spacing);
        let choices = Rc::new(FlyoutChoices::new(self, editor));
        let stack = StackPanel::new();
        stack.set_spacing(2.0);
        if choices.count() > 0 {
            let tiles = tiles(&choices, done);
            tiles.set_columns(columns);
            tiles.set_tile_spacing(spacing);
            let scroll = ScrollViewer::new();
            scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
            scroll.set_max_height(MAX_HEIGHT);
            scroll.set_content(Some(Rc::new(tiles)));
            stack.children().add(scroll);
        }
        choices.add_rows(&stack, done);
        stack.upcast()
    }
}

/// A command under a gallery of the editor.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyoutRow {
    pub text: String,
    /// The name of its icon, or nothing.
    pub icon: &'static str,
    pub is_enabled: bool,
    /// Whether it is on, for one that can be.
    pub is_checked: Option<bool>,
}

/// What a gallery of the editor offers for what is selected now, for a ribbon that shows it in a
/// control of its own.
pub struct FlyoutChoices {
    gallery: Gallery,
    editor: WeakRef<PresentationEditor>,
}

impl FlyoutChoices {
    pub(super) fn new(gallery: Gallery, editor: &PresentationEditor) -> Self {
        Self { gallery, editor: editor.to_ref().downgrade() }
    }

    /// The tiles in their groups. What they show is made when they are first drawn.
    pub fn groups(&self) -> Vec<TileGroup> {
        let group = |part: &Part| {
            let tile = |choice: &Choice| Tile { name: choice.name.clone(), draw: Rc::clone(&choice.draw) };
            TileGroup::new(part.title.clone(), part.choices.iter().map(tile).collect())
        };
        self.gallery.parts.iter().map(group).collect()
    }

    /// The number of the tiles of all groups.
    pub fn count(&self) -> usize {
        self.gallery.parts.iter().map(|part| part.choices.len()).sum()
    }

    /// The size of a tile that suits what it shows, without a label.
    pub fn tile_size(&self) -> (f64, f64) {
        self.gallery.tile
    }

    /// Where the tiles have their names.
    pub fn labels(&self) -> TileLabels {
        self.gallery.labels
    }

    /// The tile that what is selected has now.
    pub fn selected(&self) -> Option<usize> {
        self.gallery.selected
    }

    /// What is under the tiles.
    pub fn rows(&self) -> Vec<FlyoutRow> {
        let Some(status) = self.editor.upgrade().and_then(|editor| editor.status()) else { return Vec::new() };
        let row = |row: &Row| match row {
            Row::Command(command) => FlyoutRow {
                text: command.label().to_owned(),
                icon: command.icon().unwrap_or_default(),
                is_enabled: status.is_enabled(*command),
                is_checked: EditorStatus::is_toggle(*command).then(|| status.is_checked(*command)),
            },
            Row::Other(text, icon, is_enabled, _) => FlyoutRow {
                text: text.clone(),
                icon,
                is_enabled: *is_enabled && !status.is_read_only,
                is_checked: None,
            },
        };
        self.gallery.rows.iter().map(row).collect()
    }

    /// Does what a row stands for.
    pub fn pick_row(&self, index: usize) {
        let Some(editor) = self.editor.upgrade() else { return };
        editor.focus_slide();
        match self.gallery.rows.get(index) {
            Some(Row::Command(command)) => drop(editor.execute(*command)),
            Some(Row::Other(.., run)) => run(&editor),
            None => {}
        }
    }

    fn add_rows(self: &Rc<Self>, stack: &StackPanel, done: &Rc<dyn Fn()>) {
        let rows = self.rows();
        if !rows.is_empty() && stack.children().count() > 0 {
            stack.children().add(Separator::new());
        }
        for (index, row) in rows.into_iter().enumerate() {
            let icon = OfficeIcon::of(row.icon);
            let text = if row.is_checked == Some(true) { format!("{} ✓", row.text) } else { row.text };
            let button = flyout_row(&text, icon.as_deref().map(|icon| -> &Control { icon }));
            button.set_is_enabled(row.is_enabled);
            let (choices, done) = (Rc::clone(self), Rc::clone(done));
            button.click(move |_, _| {
                done();
                choices.pick_row(index);
            });
            stack.children().add(button);
        }
    }

    fn run(&self, index: usize) -> Option<Run> {
        self.gallery.parts.iter().flat_map(|part| &part.choices).nth(index).map(|choice| Rc::clone(&choice.run))
    }

    /// Shows on the slide what a tile would do, or the slide as it is. Galleries whose tiles say
    /// enough show nothing.
    pub fn preview(&self, index: Option<usize>) {
        let Some(session) = self.editor.upgrade().and_then(|editor| editor.session()) else { return };
        match index.filter(|_| self.gallery.previews).and_then(|index| self.run(index)) {
            Some(run) => session.preview(Some(&|editor: &mut Editor| run(editor))),
            None => session.preview(None),
        }
    }

    /// Does what a tile stands for.
    pub fn pick(&self, index: usize) -> bool {
        let Some(editor) = self.editor.upgrade() else { return false };
        let (Some(session), Some(run)) = (editor.session(), self.run(index)) else { return false };
        session.edit(|editor| run(editor));
        editor.focus_slide();
        if let Some(after) = &self.gallery.after {
            after(&editor);
        }
        true
    }
}

fn tiles(choices: &Rc<FlyoutChoices>, done: &Rc<dyn Fn()>) -> Ref<TileGallery> {
    let tiles = TileGallery::new();
    let (width, height) = choices.tile_size();
    tiles.set_tile_size(width, height);
    tiles.set_labels(choices.labels());
    tiles.set_horizontal_alignment(HorizontalAlignment::Left);
    tiles.set_margin(Thickness::new(0.0, 0.0, 14.0, 0.0));
    tiles.set_groups(choices.groups());
    tiles.set_selected(choices.selected());
    let seen = Rc::clone(choices);
    tiles.previewed(move |index| seen.preview(index)).detach();
    let (choices, done) = (Rc::clone(choices), Rc::clone(done));
    tiles
        .picked(move |index| {
            done();
            choices.pick(index);
        })
        .detach();
    tiles
}

/// Puts commands under what a flyout has in it.
pub(super) fn add_rows(stack: &StackPanel, rows: Vec<Row>, editor: &PresentationEditor, done: &Rc<dyn Fn()>) {
    let gallery = Gallery { rows, ..Gallery::new((0.0, 0.0), 1) };
    Rc::new(FlyoutChoices::new(gallery, editor)).add_rows(stack, done);
}

/// A palette whose colors are seen on the slide while the pointer is over them.
pub(super) fn palette(
    editor: &PresentationEditor,
    none: Option<&str>,
    selected: Option<PaletteColor>,
    done: &Rc<dyn Fn()>,
    set: impl Fn(&mut Editor, PaletteColor) + 'static,
    picked: impl Fn(&PresentationEditor, PaletteColor) + 'static,
) -> Ref<ColorPalette> {
    let palette = ColorPalette::new();
    if let Some(session) = editor.session() {
        let context = session.read(|editor| editor.laid().context.clone());
        palette.set_scheme(&context.theme.colors, &context.colors);
    }
    palette.set_none(none);
    palette.set_selected(selected);
    let set: SetColor = Rc::new(set);
    let (weak, change) = (editor.to_ref().downgrade(), Rc::clone(&set));
    palette
        .previewed(move |color| {
            let Some(session) = weak.upgrade().and_then(|editor| editor.session()) else { return };
            match color {
                Some(color) => session.preview(Some(&|editor: &mut Editor| change(editor, color))),
                None => session.preview(None),
            }
        })
        .detach();
    let close = Rc::clone(done);
    let (weak, done) = (editor.to_ref().downgrade(), Rc::clone(done));
    palette
        .picked(move |color| {
            let Some(editor) = weak.upgrade() else { return };
            let Some(session) = editor.session() else { return };
            done();
            session.edit(|editor| set(editor, color));
            picked(&editor, color);
            editor.focus_slide();
        })
        .detach();
    connect_eyedropper(&palette, {
        let weak = editor.to_ref().downgrade();
        move || weak.upgrade()?.session()
    });
    let done = Rc::clone(&close);
    palette.eyedropper_requested(move || done()).detach();
    palette
}

/// Lets a palette take a color from the slide.
pub(crate) fn connect_eyedropper(
    palette: &Ref<ColorPalette>,
    session: impl Fn() -> Option<Rc<PresentationSession>> + 'static,
) {
    palette.set_has_eyedropper(true);
    let weak = palette.downgrade();
    palette
        .eyedropper_requested(move || {
            let (Some(palette), Some(session)) = (weak.upgrade(), session()) else { return };
            session.preview(None);
            // The palette stays alive until the color is there.
            session.pick_color(Rc::new(move |color| {
                if let Some(color) = color {
                    palette.pick(PaletteColor::of_color(color));
                }
            }));
        })
        .detach();
}
