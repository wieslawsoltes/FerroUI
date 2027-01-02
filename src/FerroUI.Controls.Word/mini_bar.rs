//! The small tool bar beside text that was just selected with the pointer. It changes the look of
//! the text without a way to the ribbon, fades while the pointer goes away, and is gone as soon as
//! something else is done.

use crate::canvas::Selecting;
use crate::colors::Colors;
use crate::commands::WordCommand;
use crate::dialogs::form::{later, View};
use crate::flyouts::WordFlyout;
use crate::panes::flat_button;
use crate::word_editor::WordEditor;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Brushes, Color};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Rect, Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::popup_positioning::{PopupAnchor, PopupGravity};
use ferroui_controls::primitives::{Popup, ToggleButton};
use ferroui_controls::{
    Border, Button, ContextMenu, Control, FlyoutPresenter, PlacementMode, Separator, StackPanel,
    TextBlock, ToolTip,
};
use ferroui_controls_office::{FontBox, FontSizeBox, OfficeIcon};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// How long a selection stays before the bar comes, so that it is not in the way of more clicks.
const DELAY: Duration = Duration::from_millis(250);
/// How far the pointer is from the bar when it begins to fade, and when it is gone.
const FADES: f64 = 40.0;
const GONE: f64 = 180.0;
/// How far the bar is above the pointer, and above a menu.
const ABOVE: f64 = 22.0;
const ABOVE_MENU: f64 = 6.0;

/// The bar while it is shown.
pub(crate) struct MiniBar {
    pub popup: Ref<Popup>,
    pub font: Ref<FontBox>,
    pub size: Ref<FontSizeBox>,
    toggles: Vec<(WordCommand, Ref<ToggleButton>)>,
    /// The lines under the icons of palettes, in the color that was chosen last.
    lines: Vec<(WordFlyout, Ref<Border>)>,
    /// How many palettes and lists of the bar are open.
    open: Rc<Cell<usize>>,
}

impl MiniBar {
    fn is_in_use(&self) -> bool {
        self.open.get() > 0
            || self.font.is_drop_down_open()
            || self.size.is_drop_down_open()
            || self.font.is_keyboard_focus_within()
            || self.size.is_keyboard_focus_within()
    }

    /// How far a point of a control is from the bar.
    fn distance(&self, from: &Control, at: Point) -> Option<f64> {
        let bar = self.popup.child()?;
        if bar.bounds().width <= 0.0 {
            return None;
        }
        let corner = bar.point_to_screen(Point::default());
        let corner = from.point_to_client(corner);
        let area = Rect::new(corner.x, corner.y, bar.bounds().width, bar.bounds().height);
        let beyond = |at: f64, from: f64, to: f64| (from - at).max(at - to).max(0.0);
        let x = beyond(at.x, area.x, area.right());
        let y = beyond(at.y, area.y, area.bottom());
        Some(x.hypot(y))
    }

    fn fade(&self, distance: f64) {
        if let Some(bar) = self.popup.child() {
            let left = (GONE - distance) / (GONE - FADES);
            bar.set_opacity(left.clamp(0.0, 1.0));
        }
    }
}

/// An icon for a button of the bar, which is smaller than those of a ribbon.
fn icon_of(name: &str) -> Option<Ref<OfficeIcon>> {
    let icon = OfficeIcon::of(name)?;
    icon.set_width(16.0);
    icon.set_height(16.0);
    Some(icon)
}

fn space(button: &Button, room: f64) {
    button.set_padding(Thickness::new(room, 4.0, room, 4.0));
    // The text stays selected, and keys go on to it.
    button.set_focusable(false);
}

impl WordEditor {
    /// Shows the bar for what is selected, lets it fade, or takes it away.
    pub(crate) fn connect_mini_bar(&self, canvas: &Ref<crate::WordCanvas>) {
        let (weak, own) = (self.to_ref().downgrade(), canvas.downgrade());
        let handler = move |change| {
            let Some(this) = weak.upgrade() else { return };
            if !own.upgrade().is_some_and(|own| this.is_current(&own)) {
                return;
            }
            match change {
                Selecting::Done(at) => this.await_mini_bar(at),
                Selecting::Moved(at) => this.fade_mini_bar(at),
                Selecting::Ended => this.hide_mini_bar(),
                Selecting::Left => this.leave_mini_bar(),
            }
        };
        canvas.set_selecting_handler(Some(Rc::new(handler)));
    }

    fn has_text_selected(&self) -> bool {
        self.session().is_some_and(|session| {
            session.read(|editor| {
                !editor.selection().range().is_empty() && editor.selected_object().is_none()
            })
        })
    }

    fn await_mini_bar(&self, at: Point) {
        self.hide_mini_bar();
        if !self.shows_mini_bar() || self.is_read_only() || !self.has_text_selected() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::run_once(
            move || {
                if let Some(this) = weak.upgrade() {
                    this.show_mini_bar(at, ABOVE);
                }
            },
            DELAY,
            DispatcherPriority::BACKGROUND,
        );
        *self.mini_timer().borrow_mut() = Some(timer);
    }

    pub(crate) fn hide_mini_bar(&self) {
        *self.mini_timer().borrow_mut() = None;
        let bar = self.mini_bar().borrow_mut().take();
        if let Some(bar) = bar {
            bar.popup.set_is_open(false);
        }
    }

    /// The focus goes from the text, maybe to a box of the bar.
    fn leave_mini_bar(&self) {
        let weak = self.to_ref().downgrade();
        later(move || {
            let Some(this) = weak.upgrade() else { return };
            let bar = this.mini_bar().borrow().clone();
            let is_left = bar.is_some_and(|bar| !bar.is_in_use());
            if is_left && !this.canvas().is_focused() {
                this.hide_mini_bar();
            }
        });
    }

    fn fade_mini_bar(&self, at: Point) {
        let bar = self.mini_bar().borrow().clone();
        let Some(bar) = bar.filter(|bar| !bar.is_in_use()) else {
            return;
        };
        let Some(distance) = bar.distance(self.canvas(), at) else {
            return;
        };
        if distance >= GONE {
            self.hide_mini_bar();
        } else {
            bar.fade(distance);
        }
    }

    /// Shows the bar above the menu for the selected text.
    pub(crate) fn show_mini_bar_with(&self, menu: &Ref<ContextMenu>, at: Point) {
        if !self.shows_mini_bar() || self.is_read_only() {
            return;
        }
        self.show_mini_bar(at, ABOVE_MENU);
        let Some(bar) = self.mini_bar().borrow().clone() else {
            return;
        };
        // The menu has the focus, and the bar goes with it unless it is used.
        bar.open.set(bar.open.get() + 1);
        let weak = self.to_ref().downgrade();
        menu.closed(move |_, _| {
            bar.open.set(bar.open.get().saturating_sub(1));
            let is_over = bar.popup.child().is_some_and(|bar| bar.is_pointer_over());
            let is_shown = |this: &Ref<WordEditor>| {
                let shown = this.mini_bar().borrow();
                shown.as_ref().is_some_and(|shown| Rc::ptr_eq(shown, &bar))
            };
            if let Some(this) = weak.upgrade().filter(|this| !is_over && is_shown(this)) {
                this.hide_mini_bar();
            }
        });
    }

    /// Shows the bar above a point of the pages.
    fn show_mini_bar(&self, at: Point, above: f64) {
        self.hide_mini_bar();
        if !self.has_text_selected() {
            return;
        }
        let bar = self.make_mini_bar();
        let (popup, canvas) = (&bar.popup, self.canvas());
        popup.set_placement_target(canvas);
        popup.set_popup_parent(Some(&canvas.clone().upcast()));
        // The pages hear of the pointer as if the bar was not there.
        popup.set_is_light_dismiss_enabled(false);
        popup.set_placement(PlacementMode::AnchorAndGravity);
        popup.set_placement_anchor(PopupAnchor::TOP_LEFT);
        popup.set_placement_gravity(PopupGravity::TOP_RIGHT);
        popup.set_placement_rect(Some(Rect::new(at.x + 6.0, at.y - above, 1.0, 1.0)));
        let weak = self.to_ref().downgrade();
        let own = Rc::downgrade(&bar);
        popup
            .closed(move || {
                let Some(this) = weak.upgrade() else { return };
                let is_own =
                    |bar: &Rc<MiniBar>| own.upgrade().is_some_and(|own| Rc::ptr_eq(&own, bar));
                let is_shown = this.mini_bar().borrow().as_ref().is_some_and(is_own);
                if is_shown {
                    *this.mini_bar().borrow_mut() = None;
                }
            })
            .detach();
        *self.mini_bar().borrow_mut() = Some(Rc::clone(&bar));
        self.update_mini_bar();
        bar.popup.set_is_open(true);
    }

    /// Shows the look of the text in the bar.
    pub(crate) fn update_mini_bar(&self) {
        let bar = self.mini_bar().borrow().clone();
        let (Some(bar), Some(format)) = (bar, self.canvas().format()) else {
            return;
        };
        bar.font.set_font(format.font.as_deref());
        let size = format.run.size.map(|half| f64::from(half) / 2.0);
        bar.size.set_size(size, false);
        for (command, button) in &bar.toggles {
            let state = self.canvas().state(*command, &format);
            button.set_is_enabled(state.is_enabled);
            button.set_is_checked(Some(state.is_checked));
        }
        for (flyout, line) in &bar.lines {
            let color = self.last_color_shown(*flyout);
            let brush =
                ImmutableSolidColorBrush::new(color.unwrap_or(Color::from_argb(0, 0, 0, 0)));
            line.set_background(Some(Rc::new(brush)));
        }
    }

    fn make_mini_bar(&self) -> Rc<MiniBar> {
        let weak = self.to_ref().downgrade();
        let open = Rc::new(Cell::new(0));
        let mut maker = Maker {
            editor: self,
            weak: weak.clone(),
            open: Rc::clone(&open),
            toggles: Vec::new(),
            lines: Vec::new(),
        };
        let (font, size) = (FontBox::new(), FontSizeBox::new());
        if let Some(session) = self.session() {
            let fonts = Colors::of(&session).theme_fonts();
            font.set_theme_fonts(&[&fonts[0], &fonts[1]]);
        }
        font.set_width(150.0);
        size.set_width(76.0);
        for (view, name) in [
            (&*font as &Control, "Font"),
            (&*size as &Control, "Font Size"),
        ] {
            ToolTip::set_tip(view, Some(Rc::new(name.to_owned())));
            AutomationProperties::set_name(view, Some(name));
        }
        let own = weak.clone();
        font.picked(move |name| {
            if let Some(this) = own.upgrade() {
                this.set_font(name);
                this.canvas().focus();
            }
        })
        .detach();
        size.picked(move |size| {
            if let Some(this) = weak.upgrade() {
                this.set_font_size(size);
                this.canvas().focus();
            }
        })
        .detach();
        let first = [
            font.clone().upcast(),
            size.clone().upcast(),
            maker.command(WordCommand::GrowFont),
            maker.command(WordCommand::ShrinkFont),
            maker.command(WordCommand::FormatPainter),
            maker.list(WordFlyout::Styles),
        ];
        let second = [
            maker.toggle(WordCommand::Bold),
            maker.toggle(WordCommand::Italic),
            maker.toggle(WordCommand::Underline),
            line(),
            maker.palette(WordFlyout::Highlight),
            maker.palette(WordFlyout::FontColor),
            line(),
            maker.list(WordFlyout::Bullets),
            maker.list(WordFlyout::Numbering),
            line(),
            maker.command(WordCommand::LinkDialog),
            maker.command(WordCommand::NewComment),
        ];
        let rows = StackPanel::new();
        rows.set_spacing(4.0);
        for parts in [first.to_vec(), second.to_vec()] {
            let parts = side_by_side(parts, 2.0);
            parts.set_horizontal_alignment(HorizontalAlignment::Left);
            rows.children().add(parts);
        }
        AutomationProperties::set_name(&rows, Some("Mini Toolbar"));
        let frame = FlyoutPresenter::new();
        frame.set_content(Some(Control::boxed(&rows)));
        frame.set_padding(Thickness::uniform(6.0));
        frame.set_min_height(0.0);
        frame.set_max_width(f64::INFINITY);
        frame.set_focusable(false);
        let popup = Popup::new();
        popup.set_child(frame);
        Rc::new(MiniBar {
            popup,
            font,
            size,
            toggles: maker.toggles,
            lines: maker.lines,
            open,
        })
    }
}

fn side_by_side(parts: impl IntoIterator<Item = View>, space: f64) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_orientation(Orientation::Horizontal);
    panel.set_spacing(space);
    for part in parts {
        part.set_vertical_alignment(VerticalAlignment::Center);
        panel.children().add(part);
    }
    panel
}

/// A line between buttons.
fn line() -> View {
    let line = Separator::new();
    line.set_width(1.0);
    line.set_height(18.0);
    line.set_margin(Thickness::new(3.0, 0.0, 3.0, 0.0));
    line.upcast()
}

struct Maker<'a> {
    editor: &'a WordEditor,
    weak: WeakRef<WordEditor>,
    open: Rc<Cell<usize>>,
    toggles: Vec<(WordCommand, Ref<ToggleButton>)>,
    lines: Vec<(WordFlyout, Ref<Border>)>,
}

impl Maker<'_> {
    fn command(&self, command: WordCommand) -> View {
        let button = flat_button("", command.name());
        button.set_content(icon_of(command.icon()).map(|icon| Control::boxed(&icon)));
        space(&button, 5.0);
        let weak = self.weak.clone();
        button.click(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            if command.asks() || command.opens_pane() {
                this.hide_mini_bar();
            }
            this.run(command);
        });
        button.upcast()
    }

    fn toggle(&mut self, command: WordCommand) -> View {
        let button = ToggleButton::new();
        button.set_content(icon_of(command.icon()).map(|icon| Control::boxed(&icon)));
        button.set_background(Some(Brushes::transparent()));
        button.set_border_thickness(Thickness::default());
        button.set_min_width(0.0);
        button.set_min_height(0.0);
        button.set_vertical_alignment(VerticalAlignment::Center);
        space(&button, 5.0);
        ToolTip::set_tip(&button, Some(Rc::new(command.name().to_owned())));
        AutomationProperties::set_name(&button, Some(command.name()));
        let weak = self.weak.clone();
        button.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.run(command);
                this.update_mini_bar();
            }
        });
        self.toggles.push((command, button.clone()));
        button.upcast()
    }

    /// A button that opens a list.
    fn list(&self, flyout: WordFlyout) -> View {
        let button = flat_button("", flyout.label());
        let icon = icon_of(flyout.icon()).map(|icon| icon.upcast());
        let parts = side_by_side(icon.into_iter().chain([arrow().upcast()]), 3.0);
        button.set_content(Some(Control::boxed(&parts)));
        space(&button, 4.0);
        self.open_with(&button, flyout);
        button.upcast()
    }

    /// A button with the color that was chosen last, and one beside it for another color.
    fn palette(&mut self, flyout: WordFlyout) -> View {
        let apply = flat_button("", flyout.label());
        let parts = StackPanel::new();
        if let Some(icon) = icon_of(flyout.icon()) {
            icon.set_height(13.0);
            parts.children().add(icon);
        }
        let line = Border::new();
        line.set_height(3.0);
        parts.children().add(line.clone());
        apply.set_content(Some(Control::boxed(&parts)));
        space(&apply, 5.0);
        let weak = self.weak.clone();
        apply.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.apply_last_color(flyout);
            }
        });
        self.lines.push((flyout, line));
        let other = flat_button("", &format!("More {}s", flyout.label()));
        other.set_content(Some(Control::boxed(arrow())));
        space(&other, 2.0);
        self.open_with(&other, flyout);
        side_by_side([apply.upcast(), other.upcast()], 0.0).upcast()
    }

    fn open_with(&self, button: &Button, flyout: WordFlyout) {
        let flyout = self.editor.flyout(flyout);
        let open = Rc::clone(&self.open);
        flyout.opened(move || open.set(open.get() + 1)).detach();
        let open = Rc::clone(&self.open);
        let closed = move || open.set(open.get().saturating_sub(1));
        flyout.closed(closed).detach();
        button.set_flyout(&flyout);
    }
}

/// The sign that something opens.
fn arrow() -> Ref<TextBlock> {
    let arrow = TextBlock::new();
    arrow.set_text(Some("\u{25BE}"));
    arrow.set_font_size(10.0);
    arrow.set_vertical_alignment(VerticalAlignment::Center);
    arrow
}
