//! Command bars: the toolbars and context menus that macros add commands to.

use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// All command bars of an application. The application shows the commands that macros add to them.
#[derive(Clone, Default)]
pub struct CommandBars(Rc<Bars>);

#[derive(Default)]
struct Bars {
    list: RefCell<Vec<Rc<CommandBar>>>,
    /// Runs a built-in command by the name that the ribbon has for it.
    execute: RefCell<Option<Execute>>,
}

type Execute = Rc<dyn Fn(&str) -> Outcome<()>>;

/// A toolbar, or a menu that opens at the pointer.
#[derive(Default)]
pub struct CommandBar {
    name: RefCell<String>,
    /// Whether it opens at the pointer.
    pub is_popup: bool,
    /// Whether it belongs to the application.
    pub is_built_in: bool,
    is_visible: Cell<bool>,
    is_disabled: Cell<bool>,
    controls: RefCell<Vec<Rc<BarControl>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarControlKind {
    #[default]
    Button,
    /// A field for a text.
    Edit,
    DropDown,
    ComboBox,
    /// A menu with a bar of its own.
    Popup,
}

/// A command of a bar.
#[derive(Default)]
pub struct BarControl {
    pub kind: BarControlKind,
    /// The number of a built-in command, or 1.
    pub id: i32,
    caption: RefCell<String>,
    macro_name: RefCell<String>,
    tag: RefCell<String>,
    parameter: RefCell<String>,
    tooltip: RefCell<Option<String>>,
    face: Cell<i32>,
    state: Cell<i32>,
    style: Cell<i32>,
    width: Cell<i32>,
    begins_group: Cell<bool>,
    is_disabled: Cell<bool>,
    is_hidden: Cell<bool>,
    items: RefCell<Vec<String>>,
    text: RefCell<String>,
    /// The commands of a menu.
    pub menu: Option<Rc<CommandBar>>,
}

impl CommandBars {
    /// The bars of an application that has these context menus, such as `Cell`. The toolbars of the
    /// versions before the ribbon are there as well, and hidden: recorded macros name them.
    pub fn new(menus: &[&str]) -> Self {
        const HIDDEN: [&str; 24] = [
            "Standard",
            "Formatting",
            "Chart",
            "Control Toolbox",
            "Drawing",
            "External Data",
            "Format Object",
            "Forms",
            "Formula Auditing",
            "Formula Bar",
            "Full Screen",
            "Picture",
            "PivotTable",
            "Protection",
            "Reviewing",
            "Ribbon",
            "Selection",
            "Status Bar",
            "Stop Recording",
            "Task Pane",
            "Visual Basic",
            "Watch Window",
            "Web",
            "WordArt",
        ];
        let bars = Self::default();
        let bar = |name: &str, is_menu: bool| {
            Rc::new(CommandBar {
                name: RefCell::new(name.to_owned()),
                is_popup: is_menu,
                is_built_in: true,
                is_visible: Cell::new(is_menu),
                ..CommandBar::default()
            })
        };
        let all = menus.iter().map(|name| bar(name, true)).chain(HIDDEN.iter().map(|name| bar(name, false)));
        bars.0.list.borrow_mut().extend(all);
        bars
    }

    /// Sets what runs a built-in command, such as `Copy`.
    pub fn set_execute(&self, execute: impl Fn(&str) -> Outcome<()> + 'static) {
        *self.0.execute.borrow_mut() = Some(Rc::new(execute));
    }

    /// The bar with a name.
    pub fn bar(&self, name: &str) -> Option<Rc<CommandBar>> {
        self.0.list.borrow().iter().find(|bar| bar.name.borrow().eq_ignore_ascii_case(name)).cloned()
    }

    pub fn bars(&self) -> Vec<Rc<CommandBar>> {
        self.0.list.borrow().clone()
    }

    /// The toolbars that macros show.
    pub fn toolbars(&self) -> Vec<Rc<CommandBar>> {
        let list = self.0.list.borrow();
        list.iter().filter(|bar| !bar.is_popup && !bar.is_built_in && bar.is_visible.get()).cloned().collect()
    }

    fn find(&self, index: &Value) -> Outcome<Rc<CommandBar>> {
        let found = match index {
            Value::String(name) => self.bar(&name.to_str()),
            index => usize::try_from(index.to_i32()? - 1).ok().and_then(|at| self.0.list.borrow().get(at).cloned()),
        };
        found.ok_or_else(Fault::argument)
    }

    fn object(&self, bar: Rc<CommandBar>) -> Value {
        Object::new(Bar { bars: self.clone(), bar }).into()
    }
}

impl CommandBar {
    pub fn name(&self) -> String {
        self.name.borrow().clone()
    }

    /// The commands that are shown.
    pub fn commands(&self) -> Vec<Rc<BarControl>> {
        self.controls.borrow().iter().filter(|control| !control.is_hidden.get()).cloned().collect()
    }
}

impl BarControl {
    /// The caption, with `&` before the letter that chooses it.
    pub fn caption(&self) -> String {
        self.caption.borrow().clone()
    }

    /// The macro that the command runs.
    pub fn macro_name(&self) -> String {
        self.macro_name.borrow().clone()
    }

    pub fn tooltip(&self) -> String {
        self.tooltip.borrow().clone().unwrap_or_else(|| self.caption.borrow().replace('&', ""))
    }

    pub fn is_enabled(&self) -> bool {
        !self.is_disabled.get()
    }

    /// Whether a button looks pressed.
    pub fn is_down(&self) -> bool {
        self.state.get() == -1
    }

    pub fn begins_group(&self) -> bool {
        self.begins_group.get()
    }

    pub fn items(&self) -> Vec<String> {
        self.items.borrow().clone()
    }

    pub fn text(&self) -> String {
        self.text.borrow().clone()
    }

    /// Notes what the user typed or chose, before the macro runs.
    pub fn set_text(&self, text: &str) {
        text.clone_into(&mut self.text.borrow_mut());
    }
}

impl HostObject for CommandBars {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "CommandBars")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }
}

struct Bar {
    bars: CommandBars,
    bar: Rc<CommandBar>,
}

impl HostObject for Bar {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "CommandBar")
    }
}

struct Controls {
    bars: CommandBars,
    bar: Rc<CommandBar>,
}

impl HostObject for Controls {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "CommandBarControls")
    }
}

struct Control {
    bars: CommandBars,
    bar: Rc<CommandBar>,
    control: Rc<BarControl>,
}

impl HostObject for Control {
    fn class(&self) -> (&'static str, &'static str) {
        let name = match self.control.kind {
            BarControlKind::Button => "CommandBarButton",
            BarControlKind::Popup => "CommandBarPopup",
            _ => "CommandBarComboBox",
        };
        ("Office", name)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn std::any::Any).downcast_ref::<Self>().is_some_and(|other| Rc::ptr_eq(&self.control, &other.control))
    }

    fn is_also(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("CommandBarControl")
    }
}

impl Controls {
    fn object(&self, control: Rc<BarControl>) -> Value {
        Object::new(Control { bars: self.bars.clone(), bar: self.bar.clone(), control }).into()
    }

    fn find(&self, index: &Value) -> Outcome<Value> {
        let controls = self.bar.controls.borrow();
        let found = match index {
            Value::String(name) => {
                let name = name.to_str().replace('&', "");
                controls.iter().find(|control| control.caption.borrow().replace('&', "").eq_ignore_ascii_case(&name))
            }
            index => usize::try_from(index.to_i32()? - 1).ok().and_then(|at| controls.get(at)),
        };
        found.cloned().map(|control| self.object(control)).ok_or_else(Fault::argument)
    }

    /// `Add([Type], [Id], [Parameter], [Before], [Temporary])`
    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let kind = match call.long_or(0, 1)? {
            1 => BarControlKind::Button,
            2 => BarControlKind::Edit,
            3 => BarControlKind::DropDown,
            4 => BarControlKind::ComboBox,
            10 => BarControlKind::Popup,
            _ => return Err(Fault::argument()),
        };
        let parameter = call.optional_text(2)?.map(|text| text.to_str()).unwrap_or_default();
        let menu = (kind == BarControlKind::Popup).then(|| Rc::new(CommandBar { is_popup: true, ..CommandBar::default() }));
        let control = BarControl { kind, id: call.long_or(1, 1)?, parameter: parameter.into(), menu, ..BarControl::default() };
        let control = Rc::new(control);
        let count = self.bar.controls.borrow().len();
        let before = call.long_or(3, count as i32 + 1)?;
        let at = usize::try_from(before - 1).ok().filter(|at| *at <= count).ok_or_else(Fault::argument)?;
        self.bar.controls.borrow_mut().insert(at, control.clone());
        Ok(self.object(control))
    }
}

/// Finds the commands with a tag or a number, also in menus.
fn find_controls(bars: &CommandBars, tag: Option<&str>, id: Option<i32>, out: &mut Vec<Value>) {
    fn visit(bars: &CommandBars, bar: &Rc<CommandBar>, fits: &dyn Fn(&BarControl) -> bool, out: &mut Vec<Value>) {
        for control in bar.controls.borrow().iter() {
            if fits(control) {
                let found = Control { bars: bars.clone(), bar: bar.clone(), control: control.clone() };
                out.push(Object::new(found).into());
            }
            if let Some(menu) = &control.menu {
                visit(bars, menu, fits, out);
            }
        }
    }
    let fits = |control: &BarControl| tag.is_none_or(|tag| *control.tag.borrow() == tag) && id.is_none_or(|id| control.id == id);
    for bar in bars.0.list.borrow().iter() {
        visit(bars, bar, &fits, out);
    }
}

fn add_bars(library: &mut Library) {
    library.class::<CommandBars>("CommandBars", |class| {
        class
            .get("Item(Index) As CommandBar", |call, this| {
                let index = call.plain(0)?;
                Ok(this.object(this.find(&index)?))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.list.borrow().len() as i32)))
            .function("Add([Name], [Position], [MenuBar], [Temporary]) As CommandBar", |call, this| {
                let name = match call.optional_text(0)? {
                    Some(name) => name.to_str(),
                    None => format!("Custom {}", this.0.list.borrow().iter().filter(|bar| !bar.is_built_in).count() + 1),
                };
                if this.bar(&name).is_some() {
                    return Err(Fault::argument());
                }
                let bar = CommandBar { name: name.into(), is_popup: call.long_or(1, 0)? == 5, ..CommandBar::default() };
                let bar = Rc::new(bar);
                this.0.list.borrow_mut().push(bar.clone());
                Ok(this.object(bar))
            })
            .method("ExecuteMso(idMso As String)", |call, this| {
                let name = call.string(0)?;
                let execute = this.0.execute.borrow().clone();
                execute.ok_or_else(|| Fault::error(445))?(&name)
            })
            .function("FindControl([Type], [Id], [Tag], [Visible]) As CommandBarControl", |call, this| {
                let tag = call.optional_text(2)?.map(|tag| tag.to_str());
                let id = if call.has(1) { Some(call.long(1)?) } else { None };
                let mut found = Vec::new();
                find_controls(this, tag.as_deref(), id, &mut found);
                Ok(found.into_iter().next().unwrap_or(Value::NOTHING))
            })
            .items(|_, this| {
                let bars = this.clone();
                let mut list = this.bars().into_iter();
                let items: Items = Box::new(move |_| Ok(list.next().map(|bar| bars.object(bar))));
                Ok(items)
            });
    });
    library.class::<Bar>("CommandBar", |class| {
        class
            .get("Name As String", |_, this| Ok(Value::text(this.bar.name())))
            .is_default()
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                *this.bar.name.borrow_mut() = name;
                Ok(())
            })
            .get("Controls As CommandBarControls", |_, this| {
                Ok(Object::new(Controls { bars: this.bars.clone(), bar: this.bar.clone() }).into())
            })
            .get("Visible As Boolean", |_, this| Ok(Value::Boolean(this.bar.is_visible.get())))
            .set("Visible(Value As Boolean)", |call, this| {
                this.bar.is_visible.set(call.flag(0)?);
                Ok(())
            })
            .get("Enabled As Boolean", |_, this| Ok(Value::Boolean(!this.bar.is_disabled.get())))
            .set("Enabled(Value As Boolean)", |call, this| {
                this.bar.is_disabled.set(!call.flag(0)?);
                Ok(())
            })
            .get("BuiltIn As Boolean", |_, this| Ok(Value::Boolean(this.bar.is_built_in)))
            .get("Type As MsoBarType", |_, this| Ok(Value::Long(if this.bar.is_popup { 2 } else { 0 })))
            .get("Position As MsoBarPosition", |_, this| Ok(Value::Long(if this.bar.is_popup { 5 } else { 1 })))
            .set("Position(Value As MsoBarPosition)", |call, _| call.long(0).map(drop))
            .method("Reset", |_, this| {
                this.bar.controls.borrow_mut().clear();
                Ok(())
            })
            .method("ShowPopup([x], [y])", |_, _| Err(Fault::error(445)))
            .function("FindControl([Type], [Id], [Tag], [Visible], [Recursive]) As CommandBarControl", |call, this| {
                let tag = call.optional_text(2)?.map(|tag| tag.to_str());
                let id = if call.has(1) { Some(call.long(1)?) } else { None };
                let controls = this.bar.controls.borrow();
                let found = controls.iter().find(|control| {
                    tag.as_ref().is_none_or(|tag| *control.tag.borrow() == *tag) && id.is_none_or(|id| control.id == id)
                });
                Ok(found.map_or(Value::NOTHING, |control| {
                    let found = Control { bars: this.bars.clone(), bar: this.bar.clone(), control: control.clone() };
                    Object::new(found).into()
                }))
            })
            .method("Delete", |_, this| {
                if this.bar.is_built_in {
                    return Err(Fault::argument());
                }
                this.bars.0.list.borrow_mut().retain(|bar| !Rc::ptr_eq(bar, &this.bar));
                Ok(())
            });
    });
    library.class::<Controls>("CommandBarControls", |class| {
        class
            .get("Item(Index) As CommandBarControl", |call, this| {
                let index = call.plain(0)?;
                this.find(&index)
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.bar.controls.borrow().len() as i32)))
            .function("Add([Type], [Id], [Parameter], [Before], [Temporary]) As CommandBarControl", |call, this| this.add(call))
            .items(|_, this| {
                let controls = this.bar.controls.borrow();
                let mut list: std::vec::IntoIter<Value> =
                    controls.iter().map(|control| this.object(control.clone())).collect::<Vec<_>>().into_iter();
                let items: Items = Box::new(move |_| Ok(list.next()));
                Ok(items)
            });
    });
}

/// Adds the members that all kinds of commands have.
fn add_control(class: &mut ClassBuilder<'_, Control>) {
    fn set(text: &RefCell<String>, call: &mut Call<'_>) -> Outcome<()> {
        let value = call.string(0)?;
        *text.borrow_mut() = value;
        Ok(())
    }
    class
        .get("Caption As String", |_, this| Ok(Value::text(this.control.caption())))
        .is_default()
        .set("Caption(Value As String)", |call, this| set(&this.control.caption, call))
        .get("OnAction As String", |_, this| Ok(Value::text(this.control.macro_name())))
        .set("OnAction(Value As String)", |call, this| set(&this.control.macro_name, call))
        .get("Tag As String", |_, this| Ok(Value::text(this.control.tag.borrow().as_str())))
        .set("Tag(Value As String)", |call, this| set(&this.control.tag, call))
        .get("Parameter As String", |_, this| Ok(Value::text(this.control.parameter.borrow().as_str())))
        .set("Parameter(Value As String)", |call, this| set(&this.control.parameter, call))
        .get("TooltipText As String", |_, this| Ok(Value::text(this.control.tooltip())))
        .set("TooltipText(Value As String)", |call, this| {
            let text = call.string(0)?;
            *this.control.tooltip.borrow_mut() = Some(text);
            Ok(())
        })
        .get("DescriptionText As String", |_, this| Ok(Value::text(this.control.tooltip())))
        .get("BeginGroup As Boolean", |_, this| Ok(Value::Boolean(this.control.begins_group.get())))
        .set("BeginGroup(Value As Boolean)", |call, this| {
            this.control.begins_group.set(call.flag(0)?);
            Ok(())
        })
        .get("Enabled As Boolean", |_, this| Ok(Value::Boolean(this.control.is_enabled())))
        .set("Enabled(Value As Boolean)", |call, this| {
            this.control.is_disabled.set(!call.flag(0)?);
            Ok(())
        })
        .get("Visible As Boolean", |_, this| Ok(Value::Boolean(!this.control.is_hidden.get())))
        .set("Visible(Value As Boolean)", |call, this| {
            this.control.is_hidden.set(!call.flag(0)?);
            Ok(())
        })
        .get("Width As Long", |_, this| Ok(Value::Long(this.control.width.get())))
        .set("Width(Value As Long)", |call, this| {
            this.control.width.set(call.long(0)?);
            Ok(())
        })
        .get("Id As Long", |_, this| Ok(Value::Long(this.control.id)))
        .get("BuiltIn As Boolean", |_, _| Ok(Value::FALSE))
        .get("Index As Long", |_, this| {
            let controls = this.bar.controls.borrow();
            let at = controls.iter().position(|control| Rc::ptr_eq(control, &this.control));
            Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
        })
        .get("Type As MsoControlType", |_, this| {
            Ok(Value::Long(match this.control.kind {
                BarControlKind::Button => 1,
                BarControlKind::Edit => 2,
                BarControlKind::DropDown => 3,
                BarControlKind::ComboBox => 4,
                BarControlKind::Popup => 10,
            }))
        })
        .get("Parent As CommandBar", |_, this| Ok(Object::new(Bar { bars: this.bars.clone(), bar: this.bar.clone() }).into()))
        .method("Delete([Temporary])", |_, this| {
            this.bar.controls.borrow_mut().retain(|control| !Rc::ptr_eq(control, &this.control));
            Ok(())
        })
        .get("FaceId As Long", |_, this| Ok(Value::Long(this.control.face.get())))
        .set("FaceId(Value As Long)", |call, this| {
            this.control.face.set(call.long(0)?);
            Ok(())
        })
        .get("State As MsoButtonState", |_, this| Ok(Value::Long(this.control.state.get())))
        .set("State(Value As MsoButtonState)", |call, this| {
            this.control.state.set(call.long(0)?);
            Ok(())
        })
        .get("Style As MsoButtonStyle", |_, this| Ok(Value::Long(this.control.style.get())))
        .set("Style(Value As MsoButtonStyle)", |call, this| {
            this.control.style.set(call.long(0)?);
            Ok(())
        })
        .get("Text As String", |_, this| Ok(Value::text(this.control.text())))
        .set("Text(Value As String)", |call, this| set(&this.control.text, call))
        .method("AddItem(Text As String, [Index])", |call, this| {
            let text = call.string(0)?;
            let mut items = this.control.items.borrow_mut();
            let at = call.long_or(1, items.len() as i32 + 1)?;
            let at = usize::try_from(at - 1).ok().filter(|at| *at <= items.len()).ok_or_else(Fault::argument)?;
            items.insert(at, text);
            Ok(())
        })
        .method("Clear", |_, this| {
            this.control.items.borrow_mut().clear();
            Ok(())
        })
        .get("ListCount As Long", |_, this| Ok(Value::Long(this.control.items.borrow().len() as i32)))
        .get("List(Index As Long) As String", |call, this| {
            let index = call.long(0)?;
            let items = this.control.items.borrow();
            let item = usize::try_from(index - 1).ok().and_then(|at| items.get(at));
            item.map(|item| Value::text(item.as_str())).ok_or_else(Fault::argument)
        })
        .get("ListIndex As Long", |_, this| {
            let text = this.control.text.borrow();
            let at = this.control.items.borrow().iter().position(|item| *item == *text);
            Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
        })
        .set("ListIndex(Value As Long)", |call, this| {
            let index = call.long(0)?;
            let item = usize::try_from(index - 1).ok().and_then(|at| this.control.items.borrow().get(at).cloned());
            this.control.set_text(&item.ok_or_else(Fault::argument)?);
            Ok(())
        })
        .get("Controls As CommandBarControls", |_, this| {
            let menu = this.control.menu.clone().ok_or_else(|| Fault::error(438))?;
            Ok(Object::new(Controls { bars: this.bars.clone(), bar: menu }).into())
        })
        .get("CommandBar As CommandBar", |_, this| {
            let menu = this.control.menu.clone().ok_or_else(|| Fault::error(438))?;
            Ok(Object::new(Bar { bars: this.bars.clone(), bar: menu }).into())
        });
}

pub(crate) fn add(library: &mut Library) {
    add_bars(library);
    for name in ["CommandBarControl", "CommandBarButton", "CommandBarPopup", "CommandBarComboBox"] {
        library.class::<Control>(name, add_control);
    }
}
