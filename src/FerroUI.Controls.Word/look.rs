//! The look of the selected picture or shape, or of the selected part of a chart: what it is, and
//! its changes.

use crate::charts;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::{Fill, FILLS};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::properties::{
    Appearance, ShapeProperties, ShapeStyle, Styled, ThemeContext,
};
use ferroui_drawingml::theme::Theme as DrawingTheme;
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml::Ns;
use ferroui_openxml::SmallStr;
use ferroui_openxml_charts::{ChartSpace, Part};
use ferroui_openxml_diagram::Diagram;
use ferroui_word_layout::document_theme;
use ferroui_word_model::edit::{Action, Editor, MemberPath};
use ferroui_word_model::{Drawing, Object, Position, Settings, Theme};
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

/// The theme of a document for its drawings, and what its names of colors stand for.
type DrawingColors = Rc<(DrawingTheme, ColorMap)>;

/// The colors, and the theme and settings of the document that they were made of.
type KeptColors = (Arc<Theme>, Arc<Settings>, DrawingColors);
/// The look of an object, and what it was made of.
type KeptLook = (Arc<Object>, DrawingColors, Rc<Appearance>);
/// A group, what in it is meant, and that as an object of its own.
type KeptMember = (Arc<Object>, MemberPath, Arc<Object>);

/// What is kept with an editor about the selected object. Each part of it knows what it was made
/// of, so nothing has to be thrown away after a change.
#[derive(Default)]
pub(crate) struct Kept {
    /// The selected part of a chart, and where that is.
    pub part: RefCell<Option<(Position, Part)>>,
    pub chart: RefCell<Option<(Arc<Object>, Rc<ChartSpace>)>>,
    /// The selected node of a diagram, and where that is.
    pub node: RefCell<Option<(Position, SmallStr)>>,
    pub diagram: RefCell<Option<(Arc<Object>, Rc<Diagram>)>>,
    /// The equation with the caret, and what of it is selected.
    pub equation: RefCell<Option<(Position, ferroui_word_layout::equations::Selection)>>,
    member: RefCell<Option<KeptMember>>,
    colors: RefCell<Option<KeptColors>>,
    look: RefCell<Option<KeptLook>>,
}

impl Kept {
    pub fn attach(editor: &mut Editor) {
        editor.attached = Some(Rc::new(Self::default()));
    }

    /// Absent for the editors behind the pictures of galleries, which have nothing to keep.
    pub fn of(editor: &Editor) -> Option<&Self> {
        editor.attached.as_deref()?.downcast_ref()
    }
}

/// The selected picture, shape, chart or group. It is the whole group too when something in it is
/// selected.
pub(crate) fn object(editor: &Editor) -> Option<(Position, Arc<Object>)> {
    let at = editor.selected_object()?;
    let paragraph = editor.document().paragraph(&at)?;
    let object = paragraph.object_at(at.offset as usize)?.clone();
    Some((at, object))
}

pub(crate) fn drawing(object: &Object) -> Option<&Drawing> {
    match object {
        Object::Drawing(drawing) => Some(drawing),
        _ => None,
    }
}

/// A drawing that is selected.
pub(crate) struct Selected(Arc<Object>);

impl Deref for Selected {
    type Target = Drawing;

    fn deref(&self) -> &Drawing {
        match &*self.0 {
            Object::Drawing(drawing) => drawing,
            _ => unreachable!("only drawings are selected"),
        }
    }
}

/// What tools for a picture or a shape show: the one that is selected in a group, or the selected
/// object.
pub(crate) fn shown(editor: &Editor) -> Option<Arc<Object>> {
    let (_, object) = object(editor)?;
    let Some((_, members)) = editor.selected_members() else {
        return Some(object);
    };
    let path = members.last()?;
    let kept = Kept::of(editor).map(|kept| &kept.member);
    if let Some((group, known, member)) = kept
        .map(RefCell::borrow)
        .as_deref()
        .and_then(Option::as_ref)
    {
        if Arc::ptr_eq(group, &object) && known == path {
            return Some(Arc::clone(member));
        }
    }
    let member = Arc::new(Object::Drawing(drawing(&object)?.member(path)?));
    if let Some(kept) = kept {
        *kept.borrow_mut() = Some((object, path.clone(), Arc::clone(&member)));
    }
    Some(member)
}

/// The drawing that is selected, which can be one in a group.
pub(crate) fn selected(editor: &Editor) -> Option<Selected> {
    let object = shown(editor)?;
    drawing(&object).is_some().then_some(Selected(object))
}

/// Does something with each of the selected drawings, as one step. `false` when nothing was done.
pub(crate) fn each(
    editor: &mut Editor,
    change: &mut dyn FnMut(&mut Editor, &Position) -> bool,
) -> bool {
    let all = editor.selected_objects();
    if all.is_empty() {
        return false;
    }
    editor.change(Action::Object, |editor| {
        let changed = all.iter().filter(|at| change(editor, at));
        changed.count() > 0
    })
}

/// Changes the selected drawings, or those that are selected in a group. `false` when there are
/// none.
pub(crate) fn change(editor: &mut Editor, change: impl FnMut(&mut Drawing)) -> bool {
    editor.change_selected(change)
}

pub(crate) fn colors(editor: &Editor) -> DrawingColors {
    let document = editor.document();
    let kept = Kept::of(editor).map(|kept| &kept.colors);
    if let Some((theme, settings, colors)) = kept
        .map(RefCell::borrow)
        .as_deref()
        .and_then(Option::as_ref)
    {
        if Arc::ptr_eq(theme, &document.theme) && Arc::ptr_eq(settings, &document.settings) {
            return Rc::clone(colors);
        }
    }
    let colors = Rc::new(document_theme(document));
    if let Some(kept) = kept {
        let source = (Arc::clone(&document.theme), Arc::clone(&document.settings));
        *kept.borrow_mut() = Some((source.0, source.1, Rc::clone(&colors)));
    }
    colors
}

/// What the selected shape looks like with its style, or what the selected part of a chart says of
/// its look.
pub(crate) fn look(editor: &Editor) -> Option<Rc<Appearance>> {
    fn own<T>(value: T) -> Option<Styled<T>> {
        Some(Styled {
            value,
            placeholder: None,
        })
    }
    if let Some((space, part)) = charts::formatted_part(editor) {
        let part = space.properties_of(part)?;
        return Some(Rc::new(Appearance {
            fill: part.fill.and_then(own),
            line: part.line.and_then(|line| own(Line::clone(&line))),
            effects: part.effects.and_then(own),
            scene: part.scene,
            shape: part.shape,
        }));
    }
    let object = shown(editor)?;
    let colors = colors(editor);
    let kept = Kept::of(editor).map(|kept| &kept.look);
    if let Some((of, with, look)) = kept
        .map(RefCell::borrow)
        .as_deref()
        .and_then(Option::as_ref)
    {
        if Arc::ptr_eq(of, &object) && Rc::ptr_eq(with, &colors) {
            return Some(Rc::clone(look));
        }
    }
    let drawing = drawing(&object)?;
    let properties = ShapeProperties::read(drawing.part("spPr")?);
    let style = drawing.part("style").map(ShapeStyle::read);
    let context = ThemeContext {
        theme: &colors.0,
        map: &colors.1,
    };
    let look = Rc::new(Appearance::resolve(
        &[&properties],
        style.as_ref(),
        None,
        context,
    ));
    if let Some(kept) = kept {
        *kept.borrow_mut() = Some((object, colors, Rc::clone(&look)));
    }
    Some(look)
}

/// Whether there is something that can be filled: a line has no area.
pub(crate) fn has_area(editor: &Editor) -> bool {
    match charts::formatted_part(editor) {
        Some((_, part)) => !part.is_line(),
        None => selected(editor)
            .is_some_and(|drawing| drawing.part("spPr").is_some() && !drawing.is_line()),
    }
}

/// Whether there is something with a line and effects. Groups and the shapes of older programs
/// have none that could be changed.
pub(crate) fn has_line(editor: &Editor) -> bool {
    charts::formatted_part(editor).is_some()
        || selected(editor).is_some_and(|drawing| drawing.part("spPr").is_some())
}

/// Whether a shape is selected that is a line with two ends.
pub(crate) fn is_line(editor: &Editor) -> bool {
    selected(editor).is_some_and(|drawing| drawing.is_line())
}

/// Whether a shape can have depth. A chart has one of its own.
pub(crate) fn can_be_solid(editor: &Editor) -> bool {
    has_area(editor) && charts::formatted_part(editor).is_none()
}

pub(crate) fn set_fill(editor: &mut Editor, fill: &Fill) -> bool {
    charts::change_part(editor, |chart, space, part| {
        chart.set_fill(space, part, fill)
    })
    .unwrap_or_else(|| {
        change(editor, |drawing| {
            drawing.set_look(&FILLS, Some(fill.write()));
        })
    })
}

/// What a shape says itself of its line.
pub(crate) fn line_of(drawing: &Drawing) -> Line {
    let props = drawing.part("spPr");
    let line = props.and_then(|props| props.child(Ns::A, "ln"));
    line.map(Line::read).unwrap_or_default()
}

/// Changes what the selected shape or part says of its line.
pub(crate) fn change_line(editor: &mut Editor, apply: &dyn Fn(&mut Line)) -> bool {
    charts::change_part(editor, |chart, space, part| {
        chart.change_line(space, part, apply)
    })
    .unwrap_or_else(|| {
        change(editor, |drawing| {
            let mut line = line_of(drawing);
            apply(&mut line);
            drawing.set_look(&["ln"], Some(line.write("ln")));
        })
    })
}

/// Changes the effects, beginning with those that are seen.
pub(crate) fn change_effects(editor: &mut Editor, apply: &dyn Fn(&mut Effects)) -> bool {
    let is_done = charts::change_part(editor, |chart, space, part| {
        chart.change_effects(space, part, apply)
    });
    is_done.unwrap_or_else(|| {
        let seen =
            look(editor).and_then(|look| Some(Effects::clone(&look.effects.as_ref()?.value)));
        let mut effects = seen.unwrap_or_default();
        apply(&mut effects);
        change(editor, |drawing| {
            drawing.set_look(&Effects::ELEMENTS, Some(effects.write()));
        })
    })
}

/// Changes the depth of a shape and how it is turned in space, beginning with what is seen.
pub(crate) fn change_solid(
    editor: &mut Editor,
    apply: &dyn Fn(&mut Scene3D, &mut Shape3D),
) -> bool {
    if !can_be_solid(editor) {
        return false;
    }
    let seen = look(editor);
    let (scene, shape) = seen
        .as_deref()
        .map(|look| (look.scene.as_deref(), look.shape.as_deref()))
        .unwrap_or_default();
    let mut scene = scene.cloned().unwrap_or_default();
    let mut shape = shape.cloned().unwrap_or_default();
    apply(&mut scene, &mut shape);
    let is_flat = scene == Scene3D::default() && shape == Shape3D::default();
    change(editor, |drawing| {
        // Without a light there is nothing to see of an edge, so both are written.
        drawing.set_look(&["scene3d"], (!is_flat).then(|| scene.write()));
        drawing.set_look(&["sp3d"], (!is_flat).then(|| shape.write()));
    })
}

/// Changes the picture of a drawing that is one.
pub(crate) fn change_blip(drawing: &mut Drawing, apply: &dyn Fn(&mut Blip)) {
    drawing.edit_part("blipFill", |fill| {
        let Some(element) = fill.child_mut(Ns::A, "blip") else {
            return;
        };
        let mut blip = Blip::read(element);
        apply(&mut blip);
        *element = blip.write();
    });
}
