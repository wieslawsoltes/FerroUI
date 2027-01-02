//! `SmartArt` with its nodes, and the layouts, styles and colors that a diagram can have.

use super::{state, DrawnObject, TextFrame2};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{CharacterProperties, TextBody};
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::SmallStr;
use ferroui_openxml_diagram::model::HierarchyBranch;
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutKind, NodePlace, OutlineEntry, StyleKind};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// A diagram in a document.
pub trait DrawnDiagram {
    /// The shape with the diagram.
    fn frame(&self) -> Rc<dyn DrawnObject>;

    fn diagram(&self) -> Outcome<Arc<Diagram>>;

    /// Changes the diagram. `change` says whether it did something.
    fn change(&self, change: &mut dyn FnMut(&mut Diagram) -> bool) -> Outcome<()>;

    /// The shapes that show a node, as the object of the application for several shapes.
    fn shapes(&self, _node: &str) -> Outcome {
        Err(Fault::error(445))
    }
}

/// A diagram as macros know it.
#[derive(Clone)]
pub struct SmartArt(pub Rc<dyn DrawnDiagram>);

/// All nodes of a diagram, those of the first level, or those below a node.
struct Nodes(SmartArt, Which);

#[derive(Clone)]
enum Which {
    All,
    Top,
    Below(SmallStr),
}

struct Node(SmartArt, SmallStr);

/// The text of a node.
struct NodeText(SmartArt, SmallStr);

/// What of a diagram a gallery is for.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Layout,
    Style,
    Colors,
}

struct Gallery(Object, Part);

/// A layout, a style or colors, with the identifier that files have for it.
struct Choice(Object, Part, String);

/// The layouts that a diagram can have: `Application.SmartArtLayouts`
pub fn smart_art_layouts(application: Object) -> Object {
    Object::new(Gallery(application, Part::Layout))
}

/// `Application.SmartArtQuickStyles`
pub fn smart_art_styles(application: Object) -> Object {
    Object::new(Gallery(application, Part::Style))
}

/// `Application.SmartArtColors`
pub fn smart_art_colors(application: Object) -> Object {
    Object::new(Gallery(application, Part::Colors))
}

/// The layout that an object stands for, for functions such as `Shapes.AddSmartArt`.
pub fn layout_of_object(object: &Object) -> Outcome<LayoutKind> {
    let choice = object.downcast::<Choice>().filter(|choice| choice.1 == Part::Layout).ok_or_else(Fault::mismatch)?;
    LayoutKind::from_id(&choice.2).ok_or_else(Fault::argument)
}

impl HostObject for SmartArt {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "SmartArt")
    }
}

impl HostObject for Nodes {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "SmartArtNodes")
    }
}

impl HostObject for Node {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "SmartArtNode")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| self.1 == other.1 && self.0 .0.frame().parent().is(&other.0 .0.frame().parent()))
    }
}

impl HostObject for Gallery {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", self.1.names().0)
    }
}

impl HostObject for Choice {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", self.1.names().1)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| self.1 == other.1 && self.2 == other.2)
    }
}

impl Part {
    /// The names of the class for all and of the class for one.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Layout => ("SmartArtLayouts", "SmartArtLayout"),
            Self::Style => ("SmartArtQuickStyles", "SmartArtQuickStyle"),
            Self::Colors => ("SmartArtColors", "SmartArtColor"),
        }
    }

    fn all(self) -> Vec<String> {
        match self {
            Self::Layout => LayoutKind::ALL.iter().map(|kind| kind.id()).collect(),
            Self::Style => StyleKind::ALL.iter().map(|kind| kind.id()).collect(),
            Self::Colors => ColorsKind::all().map(ColorsKind::id).collect(),
        }
    }

    /// The name and the group of the gallery; empty for what only a file has.
    fn words(self, id: &str) -> (String, String) {
        let words = match self {
            Self::Layout => LayoutKind::from_id(id).map(|kind| (kind.name().to_owned(), kind.category().name().to_owned())),
            Self::Style => StyleKind::from_id(id)
                .map(|kind| (kind.name().to_owned(), if kind.is_solid() { "3-D" } else { "Best Match for Document" }.to_owned())),
            Self::Colors => ColorsKind::from_id(id).map(|kind| {
                let group = kind.accent().map_or_else(|| "Primary Theme Colors".to_owned(), |accent| format!("Accent {accent}"));
                (kind.name(), group)
            }),
        };
        words.unwrap_or_default()
    }

    fn of(self, diagram: &Diagram) -> String {
        match self {
            Self::Layout => diagram.layout.id().to_owned(),
            Self::Style => diagram.style.description.id.to_string(),
            Self::Colors => diagram.colors.description.id.to_string(),
        }
    }

    /// Gives a diagram another one of this identifier, and says whether there is such a one.
    fn put(self, diagram: &mut Diagram, id: &str) -> bool {
        match self {
            Self::Layout => LayoutKind::from_id(id).map(|kind| diagram.set_layout(kind)),
            Self::Style => StyleKind::from_id(id).map(|kind| diagram.set_style(kind)),
            Self::Colors => ColorsKind::from_id(id).map(|kind| diagram.set_colors(kind)),
        }
        .is_some()
    }
}

/// The numbers of `MsoOrgChartLayoutType`.
const BRANCHES: [(i32, HierarchyBranch); 5] = [
    (1, HierarchyBranch::Standard),
    (2, HierarchyBranch::Hanging),
    (3, HierarchyBranch::Left),
    (4, HierarchyBranch::Right),
    (5, HierarchyBranch::Initial),
];

fn impossible() -> Fault {
    Fault::application("This operation is not possible for this node of the diagram.")
}

fn listed(objects: Vec<Value>) -> Items {
    let mut objects = objects.into_iter();
    Box::new(move |_| Ok(objects.next()))
}

impl SmartArt {
    fn outline(&self) -> Outcome<Vec<OutlineEntry>> {
        Ok(self.0.diagram()?.outline())
    }

    fn node(&self, id: &SmallStr) -> Value {
        Object::new(Node(self.clone(), id.clone())).into()
    }

    fn nodes(&self, which: Which) -> Value {
        Object::new(Nodes(self.clone(), which)).into()
    }

    /// Changes the diagram, which fails when there is nothing that could be changed.
    fn change(&self, mut change: impl FnMut(&mut Diagram) -> bool) -> Outcome<()> {
        let mut is_done = false;
        self.0.change(&mut |diagram| {
            is_done = change(diagram);
            is_done
        })?;
        is_done.then_some(()).ok_or_else(impossible)
    }

    fn add(&self, at: Option<&str>, place: NodePlace) -> Outcome {
        let mut new = None;
        self.change(|diagram| {
            new = diagram.add_node(at, place, "");
            new.is_some()
        })?;
        Ok(new.map_or(Value::Empty, |new| self.node(&new)))
    }

    fn part(&self, part: Part) -> Outcome {
        let id = part.of(&*self.0.diagram()?);
        Ok(Object::new(Choice(self.0.frame().application(), part, id)).into())
    }

    fn set_part(&self, call: &mut Call<'_>, part: Part) -> Outcome<()> {
        let object = call.object(0)?;
        let choice = object.downcast::<Choice>().filter(|choice| choice.1 == part).ok_or_else(Fault::mismatch)?;
        if part.of(&*self.0.diagram()?) == choice.2 {
            return Ok(());
        }
        self.change(|diagram| part.put(diagram, &choice.2)).map_err(|_| Fault::argument())
    }
}

impl Nodes {
    fn ids(&self) -> Outcome<Vec<SmallStr>> {
        let outline = self.0.outline()?;
        Ok(match &self.1 {
            Which::All => outline.into_iter().map(|own| own.id).collect(),
            Which::Top => outline.into_iter().filter(|own| own.level == 0).map(|own| own.id).collect(),
            Which::Below(parent) => {
                let at = outline.iter().position(|own| own.id == *parent).ok_or_else(|| Fault::error(424))?;
                let level = outline[at].level;
                let below = outline[at + 1..].iter().take_while(|own| own.level > level);
                below.filter(|own| own.level == level + 1).map(|own| own.id.clone()).collect()
            }
        })
    }
}

impl Node {
    /// Where it is in the outline.
    fn entry(&self) -> Outcome<(Vec<OutlineEntry>, usize)> {
        let outline = self.0.outline()?;
        let at = outline.iter().position(|own| own.id == self.1).ok_or_else(|| Fault::error(424))?;
        Ok((outline, at))
    }

    fn change(&self, mut change: impl FnMut(&mut Diagram, &str) -> bool) -> Outcome<()> {
        self.entry()?;
        self.0.change(|diagram| change(diagram, &self.1))
    }
}

impl DrawnObject for NodeText {
    fn library(&self) -> &'static str {
        self.0 .0.frame().library()
    }

    fn application(&self) -> Object {
        self.0 .0.frame().application()
    }

    fn parent(&self) -> Object {
        Object::new(Node(self.0.clone(), self.1.clone()))
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.0 .0.frame().theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        Ok((ShapeProperties::default(), None))
    }

    fn change(&self, _change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        Err(impossible())
    }

    fn text(&self) -> Outcome<TextBody> {
        let diagram = self.0 .0.diagram()?;
        diagram.text(&self.1).cloned().ok_or_else(|| Fault::error(424))
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        let mut text = self.text()?;
        change(&mut text);
        self.0.change(|diagram| diagram.set_text_body(&self.1, text.clone()))
    }

    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        self.0 .0.frame().usual_characters()
    }
}

fn common<T: HostObject>(class: &mut ClassBuilder<'_, T>, own: fn(&T) -> &SmartArt, parent: fn(&T) -> Object) {
    class.member(CallKind::Get, "Application As Object", move |call| {
        Ok(own(super::this::<T>(call.this.as_ref())?).0.frame().application().into())
    });
    class.member(CallKind::Get, "Parent As Object", move |call| Ok(parent(super::this::<T>(call.this.as_ref())?).into()));
}

fn add_gallery(library: &mut Library, part: Part) {
    let (all, one) = part.names();
    library.class::<Gallery>(all, |class| {
        class.get("Application As Object", |_, this| Ok(this.0.clone().into()));
        class.get("Parent As Object", |_, this| Ok(this.0.clone().into()));
        class.get("Count As Long", |_, this| Ok(Value::Long(this.1.all().len() as i32)));
        class.member(CallKind::Method, format!("Item(Index) As {one}"), |call| {
            let index = call.plain(0)?;
            let this = super::this::<Gallery>(call.this.as_ref())?;
            let mut all = this.1.all();
            // A number, or the identifier that files have.
            let at = match &index {
                Value::String(id) => all.iter().position(|own| own.eq_ignore_ascii_case(&id.to_str())),
                number => usize::try_from(number.to_i32()? - 1).ok().filter(|at| *at < all.len()),
            };
            let id = all.swap_remove(at.ok_or_else(Fault::argument)?);
            Ok(Object::new(Choice(this.0.clone(), this.1, id)).into())
        });
        class.is_default();
        class.items(|_, this| {
            let of = |id| Object::new(Choice(this.0.clone(), this.1, id)).into();
            Ok(listed(this.1.all().into_iter().map(of).collect()))
        });
    });
    library.class::<Choice>(one, |class| {
        class
            .get("Application As Object", |_, this| Ok(this.0.clone().into()))
            .get("Parent As Object", |_, this| Ok(Object::new(Gallery(this.0.clone(), this.1)).into()))
            .get("Id As String", |_, this| Ok(Value::text(&*this.2)))
            .get("Name As String", |_, this| Ok(Value::text(this.1.words(&this.2).0)))
            .is_default()
            .get("Category As String", |_, this| Ok(Value::text(this.1.words(&this.2).1)))
            .get("Description As String", |_, _| Ok(Value::text("")));
    });
}

pub(super) fn add(library: &mut Library) {
    for part in [Part::Layout, Part::Style, Part::Colors] {
        add_gallery(library, part);
    }
    library.class::<SmartArt>("SmartArt", |class| {
        common(class, |this| this, |this| this.0.frame().parent());
        class
            .get("AllNodes As SmartArtNodes", |_, this| Ok(this.nodes(Which::All)))
            .get("Nodes As SmartArtNodes", |_, this| Ok(this.nodes(Which::Top)))
            .get("Layout As SmartArtLayout", |_, this| this.part(Part::Layout))
            .set_either(["Layout(Value As SmartArtLayout)", "Layout(Value As Any)"], |call, this| {
                this.set_part(call, Part::Layout)
            })
            .get("QuickStyle As SmartArtQuickStyle", |_, this| this.part(Part::Style))
            .set_either(["QuickStyle(Value As SmartArtQuickStyle)", "QuickStyle(Value As Any)"], |call, this| {
                this.set_part(call, Part::Style)
            })
            .get("Color As SmartArtColor", |_, this| this.part(Part::Colors))
            .set_either(["Color(Value As SmartArtColor)", "Color(Value As Any)"], |call, this| this.set_part(call, Part::Colors))
            .get("Reverse As Long", |_, this| Ok(state(this.0.diagram()?.is_reversed())))
            .set("Reverse(Value As Long)", |call, this| {
                let is_reversed = call.flag(0)?;
                if this.0.diagram()?.is_reversed() == is_reversed {
                    return Ok(());
                }
                this.change(|diagram| diagram.set_reversed(is_reversed))
            })
            .method("Reset", |_, this| {
                this.change(|diagram| {
                    diagram.reset_shapes();
                    true
                })
            });
    });
    library.class::<Nodes>("SmartArtNodes", |class| {
        common(
            class,
            |this| &this.0,
            |this| match &this.1 {
                Which::Below(id) => Object::new(Node(this.0.clone(), id.clone())),
                _ => Object::new(this.0.clone()),
            },
        );
        class
            .function("Item(Index) As SmartArtNode", |call, this| {
                let (index, ids) = (call.long(0)?, this.ids()?);
                let id = usize::try_from(index - 1).ok().and_then(|at| ids.get(at)).ok_or_else(Fault::argument)?;
                Ok(this.0.node(id))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.ids()?.len() as i32)))
            .function("Add As SmartArtNode", |_, this| match &this.1 {
                Which::Below(parent) => this.0.add(Some(parent), NodePlace::Below),
                _ => this.0.add(None, NodePlace::After),
            })
            .items(|_, this| Ok(listed(this.ids()?.iter().map(|id| this.0.node(id)).collect())));
    });
    library.class::<Node>("SmartArtNode", |class| {
        common(class, |this| &this.0, |this| Object::new(this.0.clone()));
        class
            .get("Level As Long", |_, this| {
                let (outline, at) = this.entry()?;
                Ok(Value::Long(outline[at].level as i32 + 1))
            })
            .get("Type As MsoSmartArtNodeType", |_, this| {
                let (outline, at) = this.entry()?;
                Ok(Value::Long(if outline[at].is_assistant { 2 } else { 1 }))
            })
            .get("Hidden As Long", |_, this| this.entry().map(|_| state(false)))
            .get("Nodes As SmartArtNodes", |_, this| {
                this.entry()?;
                Ok(this.0.nodes(Which::Below(this.1.clone())))
            })
            .get("ParentNode As SmartArtNode", |_, this| {
                let (outline, at) = this.entry()?;
                let parent = outline[..at].iter().rfind(|own| own.level < outline[at].level);
                Ok(this.0.node(&parent.ok_or_else(impossible)?.id))
            })
            .get("TextFrame2 As TextFrame2", |_, this| {
                this.entry()?;
                Ok(Object::new(TextFrame2(Rc::new(NodeText(this.0.clone(), this.1.clone())))).into())
            })
            .get("Shapes As Object", |_, this| {
                this.entry()?;
                this.0 .0.shapes(&this.1)
            })
            .get("OrgChartLayout As MsoOrgChartLayoutType", |_, this| {
                let branch = this.0 .0.diagram()?.branch_layout(&this.1).ok_or_else(impossible)?;
                Ok(Value::Long(BRANCHES.iter().find(|known| known.1 == branch).map_or(-2, |known| known.0)))
            })
            .set("OrgChartLayout(Value As MsoOrgChartLayoutType)", |call, this| {
                let number = call.long(0)?;
                let branch = BRANCHES.iter().find(|known| known.0 == number).ok_or_else(Fault::argument)?.1;
                this.change(|diagram, id| diagram.set_branch_layout(id, branch))
            })
            .function(
                "AddNode([Position As MsoSmartArtNodePosition = msoSmartArtNodeDefault], \
                 [Type As MsoSmartArtNodeType = msoSmartArtNodeTypeDefault]) As SmartArtNode",
                |call, this| {
                    this.entry()?;
                    let place = match (call.long_or(0, 1)?, call.long_or(1, 1)?) {
                        (_, 2) => NodePlace::Assistant,
                        (1 | 2, 1) => NodePlace::After,
                        (3, 1) => NodePlace::Before,
                        (4, 1) => NodePlace::Above,
                        (5, 1) => NodePlace::Below,
                        _ => return Err(Fault::argument()),
                    };
                    this.0.add(Some(&this.1), place)
                },
            )
            .method("Delete", |_, this| this.change(|diagram, id| diagram.delete_node(id)))
            .method("Promote", |_, this| this.change(|diagram, id| diagram.promote(id)))
            .method("Demote", |_, this| this.change(|diagram, id| diagram.demote(id)))
            .method("ReorderUp", |_, this| this.change(|diagram, id| diagram.move_up(id)))
            .method("ReorderDown", |_, this| this.change(|diagram, id| diagram.move_down(id)));
    });
}
