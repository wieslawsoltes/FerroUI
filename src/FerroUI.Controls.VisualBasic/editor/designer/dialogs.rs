//! The dialogs for forms: the order of controls and pages, and what values of properties are chosen
//! with.

use super::FormWindow;
use crate::editor::dialogs::{check, input, is_set, named, text_of, whole_text_of};
use crate::editor::VisualBasicEditor;
use crate::forms::{color_of, number_of, SYSTEM_NAMES};
use crate::style::{brush, button, label, stack, themed, Role};
use ferroui_base::input::{InputElement, PointerPressedEventArgs};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontFamily, FontManager, FontStyle as Slant, FontWeight, TextDecorationCollection, TextDecorations};
use ferroui_base::platform::storage::{FilePickerFileType, FilePickerOpenOptions};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, Control, ListBox, TabControl, TabItem, TextBlock, TextBox, TopLevel, WrapPanel};
use ferroui_visualbasic_forms::{FontStyle, FormItem};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The colors that Visual Basic offers, from light to dark.
#[rustfmt::skip]
const PALETTE: [u32; 48] = [
    0xFFFFFF, 0xFFC0C0, 0xFFE0C0, 0xFFFFC0, 0xC0FFC0, 0xC0FFFF, 0xC0C0FF, 0xFFC0FF,
    0xE0E0E0, 0xFF8080, 0xFFC080, 0xFFFF80, 0x80FF80, 0x80FFFF, 0x8080FF, 0xFF80FF,
    0xC0C0C0, 0xFF0000, 0xFF8000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF,
    0x808080, 0xC00000, 0xC04000, 0xC0C000, 0x00C000, 0x00C0C0, 0x0000C0, 0xC000C0,
    0x404040, 0x800000, 0x804000, 0x808000, 0x008000, 0x008080, 0x000080, 0x800080,
    0x000000, 0x400000, 0x804040, 0x404000, 0x004000, 0x004040, 0x000040, 0x400040,
];

/// A list of texts.
pub(super) fn list_of(name: &str, texts: &[String], selected: Option<usize>, height: f64) -> Ref<ListBox> {
    let list = ListBox::new();
    for text in texts {
        list.items().add(Some(Rc::new(text.clone()) as Rc<dyn AnyValue>));
    }
    list.set_height(height);
    list.set_selected_index(selected.map_or(-1, |at| at as i32));
    AutomationProperties::set_name(&list, Some(name));
    list
}

/// A list whose entries the user puts into another order. Gives the control, the
/// list in it, and the places that the entries had before.
fn order_of(name: &str, texts: Vec<String>, selected: usize) -> (Ref<Control>, Ref<ListBox>, Rc<RefCell<Vec<usize>>>) {
    let list = list_of(name, &texts, Some(selected), 220.0);
    list.set_width(240.0);
    let order = Rc::new(RefCell::new((0..texts.len()).collect::<Vec<_>>()));
    let texts = Rc::new(texts);
    let step = |by: i32| {
        let (list, order, texts) = (list.downgrade(), order.clone(), texts.clone());
        move || {
            let Some(list) = list.upgrade() else { return };
            let Ok(at) = usize::try_from(list.selected_index()) else { return };
            let Some(to) = at.checked_add_signed(by as isize).filter(|to| *to < texts.len()) else { return };
            order.borrow_mut().swap(at, to);
            list.items().clear();
            for own in &*order.borrow() {
                list.items().add(Some(Rc::new(texts[*own].clone()) as Rc<dyn AnyValue>));
            }
            list.set_selected_index(to as i32);
        }
    };
    let buttons: Vec<Ref<Control>> = vec![button("Move Up", step(-1)).into_ref(), button("Move Down", step(1)).into_ref()];
    let side = stack(Orientation::Vertical, 8.0, buttons);
    side.set_vertical_alignment(VerticalAlignment::Top);
    (stack(Orientation::Horizontal, 12.0, vec![(&list).into_ref(), side.into_ref()]).into_ref(), list, order)
}

impl VisualBasicEditor {
    /// Asks for the order in which the tabulator goes through the controls of a surface.
    pub(super) fn ask_tab_order(self: &Rc<Self>, window: &Rc<FormWindow>) {
        let first = window.first();
        let within = if first.class().is_container() { first.clone() } else { first.parent().unwrap_or_else(|| window.form()) };
        let items = within.tab_order();
        let names = items.iter().map(super::full_name).collect();
        let at = items.iter().position(|own| *own == first).unwrap_or(0);
        let (content, list, order) = order_of("Tab Order", names, at);
        let window = Rc::downgrade(window);
        self.ask_with("Tab Order", content, list, move |_| {
            let Some(window) = window.upgrade().filter(|window| window.may_edit()) else { return true };
            let order: Vec<FormItem> = order.borrow().iter().map(|at| items[*at].clone()).collect();
            within.set_tab_order(&order);
            window.commit(None);
            true
        });
    }

    /// Asks for the place of the page that is shown among the others.
    pub(super) fn ask_page_order(self: &Rc<Self>, window: &Rc<FormWindow>) {
        let Some(pages) = window.pages() else { return };
        let Some(shown) = pages.shown_part() else { return };
        let names = pages.children().iter().map(|own| own.text("Caption")).collect();
        let at = shown.place().unwrap_or(0);
        let (content, list, order) = order_of("Page Order", names, at);
        let window = Rc::downgrade(window);
        self.ask_with("Page Order", content, list, move |_| {
            let Some(window) = window.upgrade().filter(|window| window.may_edit()) else { return true };
            let parts = pages.children().clone();
            for (to, from) in order.borrow().iter().enumerate() {
                parts[*from].move_to(to);
            }
            let _ = pages.design("Value", (shown.place().unwrap_or(0) as i32).into());
            window.commit(None);
            true
        });
    }

    /// Asks for the texts of the page or the tab that is shown.
    pub(super) fn ask_page_name(self: &Rc<Self>, window: &Rc<FormWindow>) {
        let Some(shown) = window.pages().and_then(|pages| pages.shown_part()) else { return };
        let fields = ["Caption", "Accelerator", "ControlTipText"];
        let titles = ["Caption:", "Accelerator Key:", "Control Tip Text:"];
        let inputs: Vec<Ref<TextBox>> = fields.iter().map(|name| input(name, &shown.text(name))).collect();
        inputs[0].set_width(280.0);
        let rows = inputs.iter().zip(titles).map(|(input, title)| named(title, input)).collect();
        let content = stack(Orientation::Vertical, 10.0, rows);
        let window = Rc::downgrade(window);
        self.ask("Rename", &content, &inputs[0].clone(), move |this| {
            let Some(window) = window.upgrade().filter(|window| window.may_edit()) else { return true };
            for (name, input) in fields.iter().zip(&inputs) {
                if let Err(reason) = shown.design_text(name, &text_of(input)) {
                    this.tell(&reason);
                    return false;
                }
            }
            window.commit(None);
            true
        });
    }

    /// Asks whether controls of Visual Basic 6 with the same name become an array.
    pub(super) fn ask_array(self: &Rc<Self>, name: &str, done: impl FnOnce(bool) + 'static) {
        let text = format!("You already have a control named '{name}'. Do you want to create a control array?");
        let options = crate::MessageOptions::of(4 | 32);
        self.desk().message(&self.host().title(), &text, &options, move |button| done(button == crate::MessageButton::Yes));
    }

    /// Asks for the rows of a list, one in each line. `accept` says whether they are right.
    pub(super) fn ask_lines(
        self: &Rc<Self>,
        name: &str,
        lines: &[String],
        accept: impl Fn(&Rc<Self>, &[String]) -> bool + 'static,
    ) {
        let text = input(name, &lines.join("\n"));
        text.set_accepts_return(true);
        text.set_width(300.0);
        text.set_height(200.0);
        let content = stack(Orientation::Vertical, 4.0, vec![label("One item in each line:").into_ref(), (&text).into_ref()]);
        self.ask(name, content, &text.clone(), move |this| {
            let text = whole_text_of(&text).replace("\r\n", "\n").replace('\r', "\n");
            let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
            while lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
            accept(this, &lines)
        });
    }

    /// Asks for a font.
    pub(in crate::editor) fn ask_font(self: &Rc<Self>, font: &FontStyle, done: impl Fn(FontStyle) + 'static) {
        let mut families: Vec<String> =
            FontManager::current().system_fonts().font_families().iter().map(|own| own.name().to_owned()).collect();
        families.sort_by_key(|name| name.to_lowercase());
        families.dedup();
        let styles = ["Regular", "Italic", "Bold", "Bold Italic"].map(str::to_owned);
        let sizes = [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72].map(|size| size.to_string());
        let style = usize::from(font.is_bold()) * 2 + usize::from(font.is_italic);
        let at = |list: &[String], own: &str| list.iter().position(|name| name.eq_ignore_ascii_case(own));
        let name = input("Font", &font.name);
        let names = list_of("Fonts", &families, at(&families, &font.name), 150.0);
        let kinds = list_of("Font Style", &styles, Some(style), 150.0);
        let size = input("Size", &font.size.to_string());
        let lengths = list_of("Sizes", &sizes, at(&sizes, &font.size.to_string()), 150.0);
        name.set_width(210.0);
        names.set_width(210.0);
        kinds.set_width(120.0);
        size.set_width(70.0);
        lengths.set_width(70.0);
        let struck = check("Strikeout", font.is_struck);
        let underlined = check("Underline", font.is_underlined);
        let sample = label("AaBbYyZz");
        sample.set_horizontal_alignment(HorizontalAlignment::Center);
        let box_of_sample = Border::new();
        box_of_sample.set_height(80.0);
        box_of_sample.set_border_thickness(Thickness::uniform(1.0));
        box_of_sample.set_clip_to_bounds(true);
        themed(&box_of_sample, |own| own.set_border_brush(Some(Role::Edge.of(own))));
        box_of_sample.set_child(Some((&sample).into_ref()));
        let now: Rc<dyn Fn() -> Option<FontStyle>> = {
            let (name, size, kinds, struck, underlined) =
                (name.clone(), size.clone(), kinds.clone(), struck.clone(), underlined.clone());
            let character_set = font.character_set;
            Rc::new(move || {
                let size = text_of(&size).replace(',', ".").parse::<f64>().ok().filter(|own| (1.0..=1638.0).contains(own))?;
                let family = text_of(&name);
                let style = kinds.selected_index();
                (!family.is_empty()).then(|| FontStyle {
                    name: family,
                    size,
                    weight: if style >= 2 { 700 } else { 400 },
                    is_italic: style == 1 || style == 3,
                    is_underlined: is_set(&underlined),
                    is_struck: is_set(&struck),
                    character_set,
                })
            })
        };
        let show: Rc<dyn Fn()> = {
            let (sample, now) = (sample.downgrade(), now.clone());
            Rc::new(move || {
                if let (Some(sample), Some(font)) = (sample.upgrade(), now()) {
                    show_sample(&sample, &font);
                }
            })
        };
        show();
        let takes = |list: &Ref<ListBox>, field: Option<&Ref<TextBox>>, texts: Vec<String>| {
            let (own, field, show) = (list.downgrade(), field.cloned(), show.clone());
            list.selection_changed(move |_, _| {
                let chosen = own.upgrade().and_then(|list| texts.get(usize::try_from(list.selected_index()).ok()?).cloned());
                if let (Some(text), Some(field)) = (chosen, &field) {
                    field.set_text(Some(&text));
                }
                show();
            });
        };
        takes(&names, Some(&name), families);
        takes(&kinds, None, styles.to_vec());
        takes(&lengths, Some(&size), sizes.to_vec());
        for field in [&name, &size] {
            let show = show.clone();
            field.text_changed(move |_, _| show());
        }
        for own in [&struck, &underlined] {
            let show = show.clone();
            own.is_checked_changed(move |_, _| show());
        }
        let column = |rows: Vec<Ref<Control>>| -> Ref<Control> { stack(Orientation::Vertical, 4.0, rows).into_ref() };
        let lists = stack(
            Orientation::Horizontal,
            12.0,
            vec![
                column(vec![named("Font:", &name), (&names).into_ref()]),
                named("Font style:", &kinds),
                column(vec![named("Size:", &size), (&lengths).into_ref()]),
            ],
        );
        let effects = stack(Orientation::Horizontal, 20.0, vec![(&struck).into_ref(), (&underlined).into_ref()]);
        let content = stack(Orientation::Vertical, 10.0, vec![lists.into_ref(), effects.into_ref(), box_of_sample.into_ref()]);
        self.ask("Font", &content, &name, move |this| match now() {
            Some(font) => {
                done(font);
                true
            }
            None => {
                this.tell("The size must be a number from 1 to 1638.");
                false
            }
        });
    }

    /// Asks for the file of a picture.
    pub(in crate::editor) fn ask_picture(self: &Rc<Self>, done: impl FnOnce(Vec<u8>) + 'static) {
        let Some(top) = TopLevel::get_top_level(Some(&self.desk)) else { return };
        let patterns = ["*.bmp", "*.gif", "*.jpg", "*.jpeg", "*.png", "*.wmf", "*.emf", "*.ico", "*.cur"];
        let kind = FilePickerFileType::new(Some("All Picture Files"));
        kind.set_patterns(Some(patterns.iter().map(|own| (*own).to_owned()).collect()));
        let mut options = FilePickerOpenOptions::new().with_file_type_filter(vec![kind]);
        options.set_title(Some("Load Picture".to_owned()));
        let own: Weak<Self> = Rc::downgrade(self);
        let picker = top.storage_provider();
        _ = Dispatcher::ui_thread().spawn_local(async move {
            let files = picker.open_file_picker_async(options).await.unwrap_or_default();
            let Some(file) = files.first() else { return };
            match crate::editor::projects::read(file).await {
                Some(data) => done(data),
                None => {
                    if let Some(this) = own.upgrade() {
                        this.tell("The file cannot be read.");
                    }
                }
            }
        });
    }
}

fn show_sample(sample: &TextBlock, font: &FontStyle) {
    sample.set_font_family(FontFamily::new(&font.name));
    sample.set_font_size((font.size * 96.0 / 72.0).clamp(4.0, 96.0));
    sample.set_font_weight(FontWeight(font.weight));
    sample.set_font_style(if font.is_italic { Slant::Italic } else { Slant::Normal });
    let mut lines = Vec::new();
    if font.is_underlined {
        lines.extend(TextDecorations::underline().iter());
    }
    if font.is_struck {
        lines.extend(TextDecorations::strikethrough().iter());
    }
    sample.set_text_decorations((!lines.is_empty()).then(|| TextDecorationCollection::from_items(lines)));
}

/// A small area in a color.
pub(in crate::editor) fn swatch(color: i32, side: f64) -> Ref<Border> {
    let swatch = Border::new();
    swatch.set_width(side);
    swatch.set_height(side);
    swatch.set_border_thickness(Thickness::uniform(1.0));
    swatch.set_border_brush(Some(brush(0xFF80_8080)));
    swatch.set_background(Some(brush(color_of(color))));
    swatch.set_vertical_alignment(VerticalAlignment::Center);
    swatch
}

/// The colors to choose from: those of a palette, and those of the system.
pub(in crate::editor) fn colors(now: i32, choose: Rc<dyn Fn(i32)>) -> Ref<Control> {
    let pressed = |control: &Ref<Control>, color: i32| {
        let choose = choose.clone();
        control.add_handler(InputElement::pointer_pressed_event(), move |_, e: &PointerPressedEventArgs| {
            e.set_handled(true);
            choose(color);
        });
    };
    let cells = WrapPanel::new();
    cells.set_width(8.0 * 24.0);
    for color in PALETTE {
        let number = number_of(color);
        let cell = swatch(number, 20.0);
        cell.set_margin(Thickness::uniform(2.0));
        if number == now {
            cell.set_border_thickness(Thickness::uniform(2.0));
            cell.set_border_brush(Some(brush(0xFF00_78D7)));
        }
        let cell: Ref<Control> = cell.into_ref();
        AutomationProperties::set_name(&cell, Some(&format!("{color:06X}")));
        pressed(&cell, number);
        cells.children().add(cell);
    }
    let rows = stack(Orientation::Vertical, 0.0, Vec::new());
    for (at, name) in SYSTEM_NAMES.iter().enumerate() {
        let number = (0x8000_0000_u32 | at as u32) as i32;
        let text = label(name);
        text.set_font_size(12.0);
        let row = stack(Orientation::Horizontal, 8.0, vec![swatch(number, 14.0).into_ref(), text.into_ref()]);
        let line = Border::new();
        line.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
        line.set_background(Some(brush(if number == now { 0x4000_78D7 } else { 0 })));
        line.set_child(Some(row.into_ref()));
        let line: Ref<Control> = line.into_ref();
        AutomationProperties::set_name(&line, Some(name));
        pressed(&line, number);
        rows.children().add(line);
    }
    let scroll = ferroui_controls::ScrollViewer::new();
    scroll.set_content(Some(Rc::new(rows.into_ref() as Ref<Control>)));
    scroll.set_height(210.0);
    scroll.set_width(210.0);
    let tabs = TabControl::new();
    for (title, page) in [("Palette", cells.into_ref() as Ref<Control>), ("System", scroll.into_ref())] {
        let item = TabItem::new();
        item.set_header(super::content(title));
        item.set_font_size(13.0);
        item.set_min_height(28.0);
        page.set_margin(Thickness::uniform(4.0));
        item.set_content(Some(Rc::new(page)));
        tabs.items().add(Some(Rc::new(item)));
    }
    tabs.set_selected_index(i32::from(now < 0));
    tabs.into_ref()
}
