//! Full `app` scenario (Analytics Workbench) implementing `huacnlee/gui-bench`'s exact
//! `1280x800` pixel specification using FerroUI's built-in retained controls.
//!
//! Obeys `IDIOMS.md` strictly:
//! - Built-in controls (`ScrollViewer`, `TextBox`, `CheckBox`, `ToggleSwitch`, `Button`,
//!   `Border`, `StackPanel`, `Grid`, `Canvas`, `TextBlock`, `RotateTransform`, `BoxShadows`).
//! - All `--rows` orders and `--rows` messages are real elements (no virtualization or culling).
//! - Switching pages rebuilds the target page content cleanly.

use crate::spec::*;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{
    BoxShadow, BoxShadows, FontWeight, IBrush, RotateTransform, TextWrapping,
};
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{CornerRadius, Ref, RelativePoint, Thickness, Vector};
use ferroui_controls::primitives::{ScrollBarVisibility, ToggleButton};
use ferroui_controls::{
    Border, Button, Canvas, CheckBox, ColumnDefinitions, Control, Grid, RowDefinitions,
    ScrollViewer, StackPanel, TextBlock, TextBox, ToggleSwitch,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Shared immutable brushes to avoid allocating identical `SolidColorBrush` instances per row.
pub struct Palette {
    pub page_bg: Rc<dyn IBrush>,
    pub card_bg: Rc<dyn IBrush>,
    pub text: Rc<dyn IBrush>,
    pub muted: Rc<dyn IBrush>,
    pub rule: Rc<dyn IBrush>,
    pub sidebar_bg: Rc<dyn IBrush>,
    pub sidebar_text: Rc<dyn IBrush>,
    pub sidebar_muted: Rc<dyn IBrush>,
    pub sidebar_rule: Rc<dyn IBrush>,
    pub nav_active: Rc<dyn IBrush>,
    pub nav_hover: Rc<dyn IBrush>,
    pub nav_icon: Rc<dyn IBrush>,
    pub nav_icon_active: Rc<dyn IBrush>,
    pub logo: Rc<dyn IBrush>,
    pub badge_bg: Rc<dyn IBrush>,
    pub topbar_bg: Rc<dyn IBrush>,
    pub input_bg: Rc<dyn IBrush>,
    pub input_border: Rc<dyn IBrush>,
    pub primary: Rc<dyn IBrush>,
    pub primary_text: Rc<dyn IBrush>,
    pub secondary_bg: Rc<dyn IBrush>,
    pub secondary_border: Rc<dyn IBrush>,
    pub user_color: Rc<dyn IBrush>,
    pub spark: Rc<dyn IBrush>,
    pub up_bg: Rc<dyn IBrush>,
    pub up_text: Rc<dyn IBrush>,
    pub down_bg: Rc<dyn IBrush>,
    pub down_text: Rc<dyn IBrush>,
    pub segment_track: Rc<dyn IBrush>,
    pub grid: Rc<dyn IBrush>,
    pub bar: Rc<dyn IBrush>,
    pub bar_previous: Rc<dyn IBrush>,
    pub switch_off: Rc<dyn IBrush>,
    pub table_header_bg: Rc<dyn IBrush>,
    pub row_rule: Rc<dyn IBrush>,
    pub row_hover: Rc<dyn IBrush>,
    pub track: Rc<dyn IBrush>,
    pub menu_hover: Rc<dyn IBrush>,
    pub transparent: Rc<dyn IBrush>,
    pub avatars: [Rc<dyn IBrush>; 8],
    pub status_bg: [Rc<dyn IBrush>; 4],
    pub status_fg: [Rc<dyn IBrush>; 4],
    pub shadow_card: BoxShadows,
    pub shadow_small: BoxShadows,
}

impl Palette {
    pub fn new() -> Rc<Self> {
        let avatars = std::array::from_fn(|i| brush(AVATAR_COLORS[i]));
        let status_bg = std::array::from_fn(|i| brush(Status::ALL[i].colors().0));
        let status_fg = std::array::from_fn(|i| brush(Status::ALL[i].colors().1));
        Rc::new(Self {
            page_bg: brush(PAGE_BG),
            card_bg: brush(CARD_BG),
            text: brush(TEXT),
            muted: brush(MUTED),
            rule: brush(RULE),
            sidebar_bg: brush(SIDEBAR_BG),
            sidebar_text: brush(SIDEBAR_TEXT),
            sidebar_muted: brush(SIDEBAR_MUTED),
            sidebar_rule: brush(SIDEBAR_RULE),
            nav_active: brush(NAV_ACTIVE),
            nav_hover: brush(NAV_HOVER),
            nav_icon: brush(NAV_ICON_COLOR),
            nav_icon_active: brush(NAV_ICON_ACTIVE),
            logo: brush(LOGO),
            badge_bg: brush(BADGE_BG),
            topbar_bg: brush(TOPBAR_BG),
            input_bg: brush(INPUT_BG),
            input_border: brush(INPUT_BORDER),
            primary: brush(PRIMARY),
            primary_text: brush(PRIMARY_TEXT),
            secondary_bg: brush(SECONDARY_BG),
            secondary_border: brush(SECONDARY_BORDER),
            user_color: brush(USER_COLOR),
            spark: brush(SPARK),
            up_bg: brush(UP_BG),
            up_text: brush(UP_TEXT),
            down_bg: brush(DOWN_BG),
            down_text: brush(DOWN_TEXT),
            segment_track: brush(SEGMENT_TRACK),
            grid: brush(GRID),
            bar: brush(BAR),
            bar_previous: brush(BAR_PREVIOUS),
            switch_off: brush(SWITCH_OFF),
            table_header_bg: brush(TABLE_HEADER_BG),
            row_rule: brush(ROW_RULE),
            row_hover: brush(ROW_HOVER),
            track: brush(TRACK),
            menu_hover: brush(MENU_HOVER),
            transparent: Rc::new(ImmutableSolidColorBrush::new(rgba(0, 0))),
            avatars,
            status_bg,
            status_fg,
            shadow_card: BoxShadows::new(BoxShadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 12.0,
                spread: 0.0,
                color: rgba(SHADOW, 26),
                is_inset: false,
            }),
            shadow_small: BoxShadows::new(BoxShadow {
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 3.0,
                spread: 0.0,
                color: rgba(SHADOW, 64),
                is_inset: false,
            }),
        })
    }
}

struct OverviewRefs {
    kpi_values: [Ref<TextBlock>; KPI_COUNT],
    segment_buttons: [Ref<Border>; 3],
    segment_labels: [Ref<TextBlock>; 3],
    bars_current: Vec<Ref<Border>>,
    bars_previous: Vec<Ref<Border>>,
    checkboxes: [Ref<CheckBox>; 4],
    compare_switch: Ref<ToggleSwitch>,
    sort_label: Ref<TextBlock>,
    rows_panel: Ref<StackPanel>,
    /// Row controls indexed by original order id `0..count`.
    row_controls: Vec<Ref<Control>>,
    /// Current child index in `rows_panel` for each original order id `0..count`.
    row_pos_by_id: RefCell<Vec<usize>>,
}

struct AppState {
    palette: Rc<Palette>,
    orders: Vec<Order>,
    messages_data: Vec<Message>,
    active_nav: Cell<usize>,
    series: Cell<usize>,
    compare: Cell<bool>,
    shown: RefCell<[bool; 4]>,
    sorted: Cell<bool>,
    search: RefCell<String>,
    menu_open: Cell<bool>,
    live: Cell<bool>,
    live_tick: Cell<u64>,
    live_started: RefCell<Option<Instant>>,
    live_timer: RefCell<Option<Rc<DispatcherTimer>>>,
    // Persistent chrome refs
    nav_rows: RefCell<Vec<(Ref<Border>, Ref<Border>, Ref<TextBlock>)>>,
    topbar_title: RefCell<Option<Ref<TextBlock>>>,
    search_box: RefCell<Option<Ref<TextBox>>>,
    spinner_box: RefCell<Option<Ref<Border>>>,
    spinner_rotate: RefCell<Option<Ref<RotateTransform>>>,
    menu_overlay: RefCell<Option<Ref<Border>>>,
    scroll_viewer: RefCell<Option<Ref<ScrollViewer>>>,
    overview: RefCell<Option<OverviewRefs>>,
}

/// Handle to a constructed `app` scenario root control and live-tick helper for deterministic runs.
pub struct AppDashboard {
    pub root: Ref<Control>,
    state: Rc<AppState>,
}

impl AppDashboard {
    pub fn build(count: usize) -> Self {
        let palette = Palette::new();
        let state = Rc::new(AppState {
            palette: palette.clone(),
            orders: orders(count),
            messages_data: messages(count),
            active_nav: Cell::new(0),
            series: Cell::new(0),
            compare: Cell::new(false),
            shown: RefCell::new([true; 4]),
            sorted: Cell::new(false),
            search: RefCell::new(String::new()),
            menu_open: Cell::new(false),
            live: Cell::new(false),
            live_tick: Cell::new(0),
            live_started: RefCell::new(None),
            live_timer: RefCell::new(None),
            nav_rows: RefCell::new(Vec::with_capacity(NAV_ITEMS.len())),
            topbar_title: RefCell::new(None),
            search_box: RefCell::new(None),
            spinner_box: RefCell::new(None),
            spinner_rotate: RefCell::new(None),
            menu_overlay: RefCell::new(None),
            scroll_viewer: RefCell::new(None),
            overview: RefCell::new(None),
        });

        let root_grid = Grid::new();
        root_grid.set_background(Some(palette.page_bg.clone()));

        // Main two-column shell: sidebar (240px) + right side (*).
        let shell = Grid::new();
        shell.set_column_definitions(ColumnDefinitions::parse("240,*").unwrap());

        let sidebar = build_sidebar(&state);
        Grid::set_column(&sidebar, 0);
        shell.children().add(sidebar.upcast::<Control>());

        // Right column: topbar (64px) + content ScrollViewer (*).
        let right = Grid::new();
        right.set_row_definitions(RowDefinitions::parse("64,*").unwrap());

        let topbar = build_topbar(&state);
        Grid::set_row(&topbar, 0);
        right.children().add(topbar.upcast::<Control>());

        let scroll = ScrollViewer::new();
        scroll.set_background(Some(palette.page_bg.clone()));
        scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
        scroll.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
        Grid::set_row(&scroll, 1);
        right.children().add(scroll.clone().upcast::<Control>());
        *state.scroll_viewer.borrow_mut() = Some(scroll);

        Grid::set_column(&right, 1);
        shell.children().add(right.upcast::<Control>());
        root_grid.children().add(shell.upcast::<Control>());

        // Export dropdown menu overlay positioned at exact window coordinates (1100, 54).
        let overlay_canvas = Canvas::new();
        overlay_canvas.set_is_hit_test_visible(true);
        let menu = build_export_menu(&state);
        Canvas::set_left(&menu, MENU_X);
        Canvas::set_top(&menu, MENU_Y);
        menu.set_is_visible(false);
        overlay_canvas.children().add(menu.clone().upcast::<Control>());
        *state.menu_overlay.borrow_mut() = Some(menu);
        root_grid.children().add(overlay_canvas.upcast::<Control>());

        // Mount initial Overview page.
        mount_page(&state, Page::Overview);

        Self { root: root_grid.upcast::<Control>(), state }
    }

    /// Deterministic live animation step (used by the benchmark driver at 144 Hz).
    pub fn step_live(&self, elapsed_ms: f64) {
        if !self.state.live.get() {
            return;
        }
        let angle = (elapsed_ms % SPINNER_PERIOD_MS as f64) / SPINNER_PERIOD_MS as f64 * 360.0;
        if let Some(rot) = self.state.spinner_rotate.borrow().as_ref() {
            rot.set_angle(angle);
        }
        let tick = (elapsed_ms as u64 / LIVE_INTERVAL_MS) + 1;
        if tick != self.state.live_tick.get() {
            self.state.live_tick.set(tick);
            if let Some(ov) = self.state.overview.borrow().as_ref() {
                for k in 0..KPI_COUNT {
                    ov.kpi_values[k].set_text(Some(&kpi_value(k, tick)));
                }
            }
        }
    }

    /// Stops any live `DispatcherTimer` cleanly before shutdown.
    pub fn stop_live(&self) {
        if let Some(timer) = self.state.live_timer.borrow_mut().take() {
            timer.stop();
        }
    }

    /// Returns the content `ScrollViewer` for inspecting scroll offset / extent.
    pub fn scroll_viewer(&self) -> Option<Ref<ScrollViewer>> {
        self.state.scroll_viewer.borrow().clone()
    }
}

fn make_text(text: &str, size: f64, weight: FontWeight, fg: &Rc<dyn IBrush>) -> Ref<TextBlock> {
    let tb = TextBlock::new();
    tb.set_text(Some(text));
    tb.set_font_size(size);
    tb.set_font_weight(weight);
    tb.set_foreground(Some(fg.clone()));
    tb
}

fn build_sidebar(state: &Rc<AppState>) -> Ref<Border> {
    let p = &state.palette;
    let sidebar = Border::new();
    sidebar.set_width(SIDEBAR_WIDTH);
    sidebar.set_background(Some(p.sidebar_bg.clone()));

    let canvas = Canvas::new();
    canvas.set_background(Some(p.transparent.clone()));

    // Brand logo (28x28, radius 8) at (20, 18) + app name at x 60 centered on y 32.
    let logo = Border::new();
    logo.set_width(LOGO_SIZE);
    logo.set_height(LOGO_SIZE);
    logo.set_corner_radius(CornerRadius::uniform(LOGO_RADIUS));
    logo.set_background(Some(p.logo.clone()));
    Canvas::set_left(&logo, 20.0);
    Canvas::set_top(&logo, 18.0);
    canvas.children().add(logo.upcast::<Control>());

    let brand = make_text(APP_NAME, TITLE_FONT, FontWeight::SemiBold, &p.primary_text);
    brand.set_height(TOPBAR_HEIGHT);
    brand.set_vertical_alignment(VerticalAlignment::Center);
    Canvas::set_left(&brand, 60.0);
    Canvas::set_top(&brand, 0.0);
    canvas.children().add(brand.upcast::<Control>());

    // 9 nav items at x 12..228, y NAV_TOP + i * NAV_STRIDE, height 40.
    let mut nav_rows = Vec::with_capacity(NAV_ITEMS.len());
    for (i, label_text) in NAV_ITEMS.iter().enumerate() {
        let row = Border::new();
        row.set_width(NAV_WIDTH);
        row.set_height(NAV_HEIGHT);
        row.set_corner_radius(CornerRadius::uniform(NAV_RADIUS));
        row.set_background(Some(if i == 0 { p.nav_active.clone() } else { p.transparent.clone() }));

        let inner = Canvas::new();
        let icon = Border::new();
        icon.set_width(NAV_ICON);
        icon.set_height(NAV_ICON);
        icon.set_corner_radius(CornerRadius::uniform(4.0));
        icon.set_background(Some(if i == 0 { p.nav_icon_active.clone() } else { p.nav_icon.clone() }));
        Canvas::set_left(&icon, 16.0);
        Canvas::set_top(&icon, (NAV_HEIGHT - NAV_ICON) * 0.5);
        inner.children().add(icon.clone().upcast::<Control>());

        let lbl = make_text(
            label_text,
            FONT_SIZE,
            FontWeight::Medium,
            if i == 0 { &p.primary_text } else { &p.sidebar_text },
        );
        lbl.set_height(NAV_HEIGHT);
        lbl.set_vertical_alignment(VerticalAlignment::Center);
        Canvas::set_left(&lbl, 44.0);
        Canvas::set_top(&lbl, 0.0);
        inner.children().add(lbl.clone().upcast::<Control>());

        if i == BADGE_ITEM {
            let badge = Border::new();
            badge.set_height(20.0);
            badge.set_corner_radius(CornerRadius::uniform(10.0));
            badge.set_padding(Thickness::symmetric(7.0, 0.0));
            badge.set_background(Some(p.badge_bg.clone()));
            let bt = make_text(&BADGE_COUNT.to_string(), 12.0, FontWeight::SemiBold, &p.primary_text);
            bt.set_vertical_alignment(VerticalAlignment::Center);
            badge.set_child(Some(bt.upcast::<Control>()));
            Canvas::set_left(&badge, NAV_WIDTH - 12.0 - 22.0);
            Canvas::set_top(&badge, 10.0);
            inner.children().add(badge.upcast::<Control>());
        }

        row.set_child(Some(inner.upcast::<Control>()));
        Canvas::set_left(&row, NAV_X);
        Canvas::set_top(&row, NAV_TOP + i as f64 * NAV_STRIDE);

        // Hover enter/exit (use WeakRef so rows never form strong Rc self-cycles).
        {
            let st = state.clone();
            let row_weak = row.downgrade();
            row.add_handler(
                InputElement::pointer_entered_event(),
                move |_, _| {
                    if st.active_nav.get() != i {
                        if let Some(row_ref) = row_weak.upgrade() {
                            row_ref.set_background(Some(st.palette.nav_hover.clone()));
                        }
                    }
                }
            );
        }
        {
            let st = state.clone();
            let row_weak = row.downgrade();
            row.add_handler(
                InputElement::pointer_exited_event(),
                move |_, _| {
                    if let Some(row_ref) = row_weak.upgrade() {
                        let bg = if st.active_nav.get() == i {
                            st.palette.nav_active.clone()
                        } else {
                            st.palette.transparent.clone()
                        };
                        row_ref.set_background(Some(bg));
                    }
                }
            );
        }
        // Click switches active nav item & page
        {
            let st = state.clone();
            row.add_handler(
                InputElement::pointer_pressed_event(),
                move |_, e| {
                    e.set_handled(true);
                    select_nav(&st, i);
                }
            );
        }

        nav_rows.push((row.clone(), icon, lbl));
        canvas.children().add(row.upcast::<Control>());
    }
    *state.nav_rows.borrow_mut() = nav_rows;

    // User rule at y = 720 and user block below.
    let rule = Border::new();
    rule.set_width(SIDEBAR_WIDTH);
    rule.set_height(1.0);
    rule.set_background(Some(p.sidebar_rule.clone()));
    Canvas::set_left(&rule, 0.0);
    Canvas::set_top(&rule, USER_RULE_Y);
    canvas.children().add(rule.upcast::<Control>());

    let avatar = Border::new();
    avatar.set_width(USER_AVATAR);
    avatar.set_height(USER_AVATAR);
    avatar.set_corner_radius(CornerRadius::uniform(USER_AVATAR * 0.5));
    avatar.set_background(Some(p.user_color.clone()));
    let init = make_text(USER_INITIALS, 12.0, FontWeight::SemiBold, &p.primary_text);
    init.set_horizontal_alignment(HorizontalAlignment::Center);
    init.set_vertical_alignment(VerticalAlignment::Center);
    avatar.set_child(Some(init.upcast::<Control>()));
    Canvas::set_left(&avatar, 20.0);
    Canvas::set_top(&avatar, 740.0);
    canvas.children().add(avatar.upcast::<Control>());

    let uname = make_text(USER_NAME, 14.0, FontWeight::Medium, &p.primary_text);
    Canvas::set_left(&uname, 64.0);
    Canvas::set_top(&uname, 738.0);
    canvas.children().add(uname.upcast::<Control>());

    let urole = make_text(USER_ROLE, 12.0, FontWeight::Normal, &p.sidebar_muted);
    Canvas::set_left(&urole, 64.0);
    Canvas::set_top(&urole, 756.0);
    canvas.children().add(urole.upcast::<Control>());

    sidebar.set_child(Some(canvas.upcast::<Control>()));
    sidebar
}

fn build_topbar(state: &Rc<AppState>) -> Ref<Border> {
    let p = &state.palette;
    let bar = Border::new();
    bar.set_height(TOPBAR_HEIGHT);
    bar.set_background(Some(p.topbar_bg.clone()));
    bar.set_border_brush(Some(p.rule.clone()));
    bar.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));

    let canvas = Canvas::new();

    // Page title at x = 264 - 240 = 24, centered on y = 32.
    let title = make_text(PAGE_TITLE, TITLE_FONT + 4.0, FontWeight::SemiBold, &p.text);
    title.set_height(TOPBAR_HEIGHT - 1.0);
    title.set_vertical_alignment(VerticalAlignment::Center);
    Canvas::set_left(&title, TOPBAR_TITLE_X - SIDEBAR_WIDTH);
    Canvas::set_top(&title, 0.0);
    canvas.children().add(title.clone().upcast::<Control>());
    *state.topbar_title.borrow_mut() = Some(title);

    // Search input at window x 676..956 (local 436), y 14..50.
    let search = TextBox::new();
    search.set_width(SEARCH_WIDTH);
    search.set_height(CONTROL_HEIGHT);
    search.set_min_height(CONTROL_HEIGHT);
    search.set_background(Some(p.input_bg.clone()));
    search.set_border_brush(Some(p.input_border.clone()));
    search.set_border_thickness(Thickness::uniform(1.0));
    search.set_corner_radius(CornerRadius::uniform(8.0));
    search.set_font_size(FONT_SIZE);
    search.set_foreground(Some(p.text.clone()));
    search.set_placeholder_text(Some(SEARCH_PLACEHOLDER));
    search.set_padding(Thickness::new(10.0, 6.0, 10.0, 6.0));
    Canvas::set_left(&search, SEARCH_X - SIDEBAR_WIDTH);
    Canvas::set_top(&search, 14.0);
    {
        let st = state.clone();
        let sb = search.downgrade();
        search.add_handler(
            TextBox::text_changed_event(),
            move |_, _| {
                if let Some(sb) = sb.upgrade() {
                    let text = sb.text().unwrap_or_default().to_ascii_lowercase();
                    if *st.search.borrow() != text {
                        *st.search.borrow_mut() = text;
                        apply_order_filters(&st);
                    }
                }
            }
        );
    }
    canvas.children().add(search.clone().upcast::<Control>());
    *state.search_box.borrow_mut() = Some(search);

    // Live ToggleSwitch at window x 976..1016 (local 736), y 21..43.
    let live_sw = make_compact_switch(p, false);
    Canvas::set_left(&live_sw, LIVE_X - SIDEBAR_WIDTH);
    Canvas::set_top(&live_sw, LIVE_Y);
    {
        let st = state.clone();
        let sw_weak = live_sw.downgrade();
        live_sw.add_handler(
            ToggleButton::is_checked_changed_event(),
            move |_, _| {
                if let Some(sw_ref) = sw_weak.upgrade() {
                    let on = sw_ref.is_checked().unwrap_or(false);
                    set_live(&st, on);
                }
            }
        );
    }
    canvas.children().add(live_sw.upcast::<Control>());

    // Spinner at window x 1040 (local 800), y 20..44 (24x24, radius 6, PRIMARY).
    let spinner = Border::new();
    spinner.set_width(SPINNER_SIZE);
    spinner.set_height(SPINNER_SIZE);
    spinner.set_corner_radius(CornerRadius::uniform(SPINNER_RADIUS));
    spinner.set_background(Some(p.primary.clone()));
    spinner.set_render_transform_origin(RelativePoint::CENTER);
    let rot = RotateTransform::with_angle(0.0);
    spinner.set_render_transform(Some(rot.clone().into()));
    spinner.set_is_visible(false);
    Canvas::set_left(&spinner, SPINNER_X - SIDEBAR_WIDTH);
    Canvas::set_top(&spinner, (TOPBAR_HEIGHT - SPINNER_SIZE) * 0.5);
    canvas.children().add(spinner.clone().upcast::<Control>());
    *state.spinner_box.borrow_mut() = Some(spinner);
    *state.spinner_rotate.borrow_mut() = Some(rot);

    // Export button at window x 1100..1196 (local 860), y 14..50.
    let export_btn = Button::new();
    export_btn.set_width(EXPORT_WIDTH);
    export_btn.set_height(CONTROL_HEIGHT);
    export_btn.set_background(Some(p.primary.clone()));
    export_btn.set_foreground(Some(p.primary_text.clone()));
    export_btn.set_corner_radius(CornerRadius::uniform(8.0));
    export_btn.set_padding(Thickness::uniform(0.0));
    export_btn.set_content(Some(Control::boxed(&make_text(
        EXPORT_LABEL,
        FONT_SIZE,
        FontWeight::SemiBold,
        &p.primary_text,
    ))));
    Canvas::set_left(&export_btn, EXPORT_X - SIDEBAR_WIDTH);
    Canvas::set_top(&export_btn, 14.0);
    {
        let st = state.clone();
        export_btn.add_handler(
            Button::click_event(),
            move |_, _| {
                let open = !st.menu_open.get();
                st.menu_open.set(open);
                if let Some(menu) = st.menu_overlay.borrow().as_ref() {
                    menu.set_is_visible(open);
                }
            }
        );
    }
    canvas.children().add(export_btn.upcast::<Control>());

    // Top-bar user avatar at window x 1220 (local 980), y 14 (36x36).
    let avatar = Border::new();
    avatar.set_width(36.0);
    avatar.set_height(36.0);
    avatar.set_corner_radius(CornerRadius::uniform(18.0));
    avatar.set_background(Some(p.user_color.clone()));
    let init = make_text(USER_INITIALS, 13.0, FontWeight::SemiBold, &p.primary_text);
    init.set_horizontal_alignment(HorizontalAlignment::Center);
    init.set_vertical_alignment(VerticalAlignment::Center);
    avatar.set_child(Some(init.upcast::<Control>()));
    Canvas::set_left(&avatar, TOPBAR_AVATAR_X - SIDEBAR_WIDTH);
    Canvas::set_top(&avatar, 14.0);
    canvas.children().add(avatar.upcast::<Control>());

    bar.set_child(Some(canvas.upcast::<Control>()));
    bar
}

fn make_compact_switch(p: &Rc<Palette>, initial: bool) -> Ref<ToggleSwitch> {
    let sw = ToggleSwitch::new();
    sw.set_width(SWITCH_WIDTH);
    sw.set_height(SWITCH_HEIGHT);
    sw.set_min_width(0.0);
    sw.set_min_height(0.0);
    sw.set_padding(Thickness::uniform(0.0));
    sw.set_off_content(None);
    sw.set_on_content(None);
    sw.set_is_checked(Some(initial));
    sw.set_background(Some(p.transparent.clone()));
    sw
}

fn build_export_menu(state: &Rc<AppState>) -> Ref<Border> {
    let p = &state.palette;
    let menu = Border::new();
    menu.set_width(MENU_WIDTH);
    menu.set_corner_radius(CornerRadius::uniform(8.0));
    menu.set_background(Some(p.card_bg.clone()));
    menu.set_border_brush(Some(p.rule.clone()));
    menu.set_border_thickness(Thickness::uniform(1.0));
    menu.set_padding(Thickness::uniform(MENU_PADDING));
    menu.set_box_shadow(p.shadow_card.clone());

    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Vertical);
    for item_label in MENU_ITEMS {
        let item = Border::new();
        item.set_height(MENU_ITEM_HEIGHT);
        item.set_corner_radius(CornerRadius::uniform(6.0));
        item.set_background(Some(p.transparent.clone()));
        item.set_padding(Thickness::new(12.0, 0.0, 12.0, 0.0));
        let lbl = make_text(item_label, FONT_SIZE, FontWeight::Normal, &p.text);
        lbl.set_vertical_alignment(VerticalAlignment::Center);
        item.set_child(Some(lbl.upcast::<Control>()));
        {
            let hover = p.menu_hover.clone();
            let item_weak = item.downgrade();
            item.add_handler(
                InputElement::pointer_entered_event(),
                move |_, _| {
                    if let Some(item_ref) = item_weak.upgrade() {
                        item_ref.set_background(Some(hover.clone()));
                    }
                }
            );
        }
        {
            let clear = p.transparent.clone();
            let item_weak = item.downgrade();
            item.add_handler(
                InputElement::pointer_exited_event(),
                move |_, _| {
                    if let Some(item_ref) = item_weak.upgrade() {
                        item_ref.set_background(Some(clear.clone()));
                    }
                }
            );
        }
        {
            let st = state.clone();
            item.add_handler(
                InputElement::pointer_pressed_event(),
                move |_, e| {
                    e.set_handled(true);
                    st.menu_open.set(false);
                    if let Some(m) = st.menu_overlay.borrow().as_ref() {
                        m.set_is_visible(false);
                    }
                }
            );
        }
        stack.children().add(item.upcast::<Control>());
    }
    menu.set_child(Some(stack.upcast::<Control>()));
    menu
}

fn select_nav(state: &Rc<AppState>, index: usize) {
    let prev = state.active_nav.replace(index);
    let p = &state.palette;
    for (i, (row, icon, lbl)) in state.nav_rows.borrow().iter().enumerate() {
        let active = i == index;
        row.set_background(Some(if active { p.nav_active.clone() } else { p.transparent.clone() }));
        icon.set_background(Some(if active { p.nav_icon_active.clone() } else { p.nav_icon.clone() }));
        lbl.set_foreground(Some(if active { p.primary_text.clone() } else { p.sidebar_text.clone() }));
    }
    if let Some(title) = state.topbar_title.borrow().as_ref() {
        title.set_text(Some(NAV_ITEMS[index]));
    }
    if page(prev) != page(index) {
        mount_page(state, page(index));
    }
}

fn mount_page(state: &Rc<AppState>, target: Page) {
    let Some(scroll) = state.scroll_viewer.borrow().clone() else {
        return;
    };
    scroll.set_offset(Vector::new(0.0, 0.0));
    match target {
        Page::Overview => {
            let (content, ov_refs) = build_overview_page(state);
            *state.overview.borrow_mut() = Some(ov_refs);
            scroll.set_content(Some(Control::boxed(&content)));
        }
        Page::Messages => {
            *state.overview.borrow_mut() = None;
            let content = build_messages_page(state);
            scroll.set_content(Some(Control::boxed(&content)));
        }
        Page::Empty => {
            *state.overview.borrow_mut() = None;
            let content = build_empty_page(state);
            scroll.set_content(Some(Control::boxed(&content)));
        }
    }
}

fn build_overview_page(state: &Rc<AppState>) -> (Ref<Control>, OverviewRefs) {
    let p = &state.palette;
    let outer = StackPanel::new();
    outer.set_orientation(Orientation::Vertical);
    outer.set_spacing(GAP);
    outer.set_margin(Thickness::uniform(CONTENT_PADDING));

    // 1. Metric cards row (4 equal columns, 16px gaps, height 112px).
    let kpi_grid = Grid::new();
    kpi_grid.set_height(KPI_HEIGHT);
    kpi_grid.set_column_definitions(ColumnDefinitions::parse("*,16,*,16,*,16,*").unwrap());

    let tick = if state.live.get() { state.live_tick.get() } else { 0 };
    let mut kpi_values_vec = Vec::with_capacity(KPI_COUNT);
    for (k, kpi) in KPIS.iter().enumerate() {
        let card = Border::new();
        card.set_height(KPI_HEIGHT);
        card.set_corner_radius(CornerRadius::uniform(CARD_RADIUS));
        card.set_background(Some(p.card_bg.clone()));
        card.set_box_shadow(p.shadow_card.clone());

        let c = Canvas::new();
        let lbl = make_text(kpi.label, 13.0, FontWeight::Normal, &p.muted);
        Canvas::set_left(&lbl, 20.0);
        Canvas::set_top(&lbl, 18.0);
        c.children().add(lbl.upcast::<Control>());

        let val_text = kpi_value(k, tick);
        let val = make_text(&val_text, 24.0, FontWeight::Bold, &p.text);
        Canvas::set_left(&val, 20.0);
        Canvas::set_top(&val, 40.0);
        c.children().add(val.clone().upcast::<Control>());
        kpi_values_vec.push(val);

        let pill = Border::new();
        pill.set_height(22.0);
        pill.set_corner_radius(CornerRadius::uniform(11.0));
        pill.set_padding(Thickness::symmetric(8.0, 0.0));
        pill.set_background(Some(if kpi.up { p.up_bg.clone() } else { p.down_bg.clone() }));
        let dt = make_text(
            kpi.delta,
            12.0,
            FontWeight::SemiBold,
            if kpi.up { &p.up_text } else { &p.down_text },
        );
        dt.set_vertical_alignment(VerticalAlignment::Center);
        pill.set_child(Some(dt.upcast::<Control>()));
        Canvas::set_left(&pill, 20.0);
        Canvas::set_top(&pill, 78.0);
        c.children().add(pill.upcast::<Control>());

        // Sparkline bars anchored to bottom y=92, right end 20px inside card.
        let spark_total_w = (SPARK_BARS as f64 - 1.0) * SPARK_STEP + SPARK_BAR_WIDTH;
        let spark_start_x = KPI_WIDTH - 20.0 - spark_total_w;
        for (s, &h) in kpi.spark.iter().enumerate() {
            let b = Border::new();
            b.set_width(SPARK_BAR_WIDTH);
            b.set_height(h);
            b.set_corner_radius(CornerRadius::uniform(2.0));
            b.set_background(Some(p.spark.clone()));
            Canvas::set_left(&b, spark_start_x + s as f64 * SPARK_STEP);
            Canvas::set_top(&b, 92.0 - h);
            c.children().add(b.upcast::<Control>());
        }

        card.set_child(Some(c.upcast::<Control>()));
        Grid::set_column(&card, (k * 2) as i32);
        kpi_grid.children().add(card.upcast::<Control>());
    }
    let kpi_values: [Ref<TextBlock>; KPI_COUNT] = kpi_values_vec.try_into().unwrap();
    outer.children().add(kpi_grid.upcast::<Control>());

    // 2. Row 2: Chart card (*) + 16px gap + Filters card (336px), height 320px.
    let row2 = Grid::new();
    row2.set_height(ROW2_HEIGHT);
    row2.set_column_definitions(ColumnDefinitions::parse("*,16,336").unwrap());

    let (chart_card, segment_buttons, segment_labels, bars_current, bars_previous) =
        build_chart_card(state);
    Grid::set_column(&chart_card, 0);
    row2.children().add(chart_card.upcast::<Control>());

    let (filters_card, checkboxes, compare_switch) = build_filters_card(state);
    Grid::set_column(&filters_card, 2);
    row2.children().add(filters_card.upcast::<Control>());

    outer.children().add(row2.upcast::<Control>());

    // 3. Orders card (header 44px + --rows real order rows of 52px).
    let (orders_card, sort_label, rows_panel, row_controls, row_pos_by_id) = build_orders_card(state);
    outer.children().add(orders_card.upcast::<Control>());

    let ov = OverviewRefs {
        kpi_values,
        segment_buttons,
        segment_labels,
        bars_current,
        bars_previous,
        checkboxes,
        compare_switch,
        sort_label,
        rows_panel,
        row_controls,
        row_pos_by_id: RefCell::new(row_pos_by_id),
    };
    (outer.upcast::<Control>(), ov)
}

fn build_chart_card(
    state: &Rc<AppState>,
) -> (Ref<Border>, [Ref<Border>; 3], [Ref<TextBlock>; 3], Vec<Ref<Border>>, Vec<Ref<Border>>) {
    let p = &state.palette;
    let card = Border::new();
    card.set_height(ROW2_HEIGHT);
    card.set_corner_radius(CornerRadius::uniform(CARD_RADIUS));
    card.set_background(Some(p.card_bg.clone()));
    card.set_box_shadow(p.shadow_card.clone());

    let canvas = Canvas::new();
    let title = make_text(CHART_TITLE, TITLE_FONT, FontWeight::SemiBold, &p.text);
    Canvas::set_left(&title, CARD_PADDING);
    Canvas::set_top(&title, CARD_PADDING);
    canvas.children().add(title.upcast::<Control>());

    // Segmented control at card x = 688 - 264 = 424, y = 232 - 216 = 16.
    let seg_track = Border::new();
    seg_track.set_height(32.0);
    seg_track.set_corner_radius(CornerRadius::uniform(8.0));
    seg_track.set_padding(Thickness::uniform(2.0));
    seg_track.set_background(Some(p.segment_track.clone()));
    let seg_row = StackPanel::new();
    seg_row.set_orientation(Orientation::Horizontal);

    let active_series = state.series.get();
    let mut seg_btns = Vec::with_capacity(3);
    let mut seg_lbls = Vec::with_capacity(3);
    for (s, label) in SEGMENTS.iter().enumerate() {
        let btn = Border::new();
        btn.set_width(SEGMENT_WIDTH);
        btn.set_height(SEGMENT_HEIGHT);
        btn.set_corner_radius(CornerRadius::uniform(6.0));
        if s == active_series {
            btn.set_background(Some(p.card_bg.clone()));
            btn.set_box_shadow(p.shadow_small.clone());
        } else {
            btn.set_background(Some(p.transparent.clone()));
        }
        let lbl = make_text(
            label,
            13.0,
            FontWeight::SemiBold,
            if s == active_series { &p.text } else { &p.muted },
        );
        lbl.set_horizontal_alignment(HorizontalAlignment::Center);
        lbl.set_vertical_alignment(VerticalAlignment::Center);
        btn.set_child(Some(lbl.clone().upcast::<Control>()));
        {
            let st = state.clone();
            btn.add_handler(
                InputElement::pointer_pressed_event(),
                move |_, e| {
                    e.set_handled(true);
                    st.series.set(s);
                    update_chart(&st);
                }
            );
        }
        seg_row.children().add(btn.clone().upcast::<Control>());
        seg_btns.push(btn);
        seg_lbls.push(lbl);
    }
    seg_track.set_child(Some(seg_row.upcast::<Control>()));
    Canvas::set_left(&seg_track, 688.0 - 264.0);
    Canvas::set_top(&seg_track, 232.0 - 216.0);
    canvas.children().add(seg_track.upcast::<Control>());

    // 4 horizontal grid lines inside chart card (plot x = 20..620, card y = line_y - 216).
    let plot_w = CHART_SLOT * CHART_BARS as f64;
    for &wy in &GRID_LINES {
        let line = Border::new();
        line.set_width(plot_w);
        line.set_height(1.0);
        line.set_background(Some(p.grid.clone()));
        Canvas::set_left(&line, 20.0);
        Canvas::set_top(&line, wy - 216.0);
        canvas.children().add(line.upcast::<Control>());
    }

    // 24 bar slots (current + optional previous-period bar).
    let compare = state.compare.get();
    let baseline_y = PLOT_BOTTOM - 216.0;
    let mut bars_current = Vec::with_capacity(CHART_BARS);
    let mut bars_previous = Vec::with_capacity(CHART_BARS);
    for i in 0..CHART_BARS {
        let slot_x = 20.0 + i as f64 * CHART_SLOT;
        let prev_h = previous_height(active_series, i);
        let prev_bar = Border::new();
        prev_bar.set_width(8.0);
        prev_bar.set_height(prev_h);
        prev_bar.set_corner_radius(CornerRadius::new(4.0, 4.0, 0.0, 0.0));
        prev_bar.set_background(Some(p.bar_previous.clone()));
        prev_bar.set_is_visible(compare);
        Canvas::set_left(&prev_bar, slot_x + 3.0);
        Canvas::set_top(&prev_bar, baseline_y - prev_h);
        canvas.children().add(prev_bar.clone().upcast::<Control>());
        bars_previous.push(prev_bar);

        let cur_h = bar_height(active_series, i);
        let cur_bar = Border::new();
        cur_bar.set_width(if compare { 8.0 } else { 17.0 });
        cur_bar.set_height(cur_h);
        cur_bar.set_corner_radius(CornerRadius::new(4.0, 4.0, 0.0, 0.0));
        cur_bar.set_background(Some(p.bar.clone()));
        Canvas::set_left(&cur_bar, if compare { slot_x + 13.0 } else { slot_x + 4.0 });
        Canvas::set_top(&cur_bar, baseline_y - cur_h);
        canvas.children().add(cur_bar.clone().upcast::<Control>());
        bars_current.push(cur_bar);
    }

    card.set_child(Some(canvas.upcast::<Control>()));
    (
        card,
        seg_btns.try_into().unwrap(),
        seg_lbls.try_into().unwrap(),
        bars_current,
        bars_previous,
    )
}

fn build_filters_card(
    state: &Rc<AppState>,
) -> (Ref<Border>, [Ref<CheckBox>; 4], Ref<ToggleSwitch>) {
    let p = &state.palette;
    let card = Border::new();
    card.set_width(FILTERS_WIDTH);
    card.set_height(ROW2_HEIGHT);
    card.set_corner_radius(CornerRadius::uniform(CARD_RADIUS));
    card.set_background(Some(p.card_bg.clone()));
    card.set_box_shadow(p.shadow_card.clone());

    let canvas = Canvas::new();
    let title = make_text(FILTERS_TITLE, TITLE_FONT, FontWeight::SemiBold, &p.text);
    Canvas::set_left(&title, CARD_PADDING);
    Canvas::set_top(&title, CARD_PADDING);
    canvas.children().add(title.upcast::<Control>());

    // 4 status checkboxes: row k at window y = 272 + 32*k (card y = 56 + 32*k), x = 20.
    let shown = *state.shown.borrow();
    let mut checkboxes = Vec::with_capacity(4);
    for (k, status) in Status::ALL.iter().enumerate() {
        let cb = CheckBox::new();
        cb.set_height(CHECK_STRIDE);
        cb.set_min_height(CHECK_STRIDE);
        cb.set_is_checked(Some(shown[k]));
        cb.set_foreground(Some(p.text.clone()));
        cb.set_font_size(FONT_SIZE);
        cb.set_padding(Thickness::new(0.0, 0.0, 0.0, 0.0));
        let cb_lbl = make_text(status.label(), FONT_SIZE, FontWeight::Normal, &p.text);
        cb_lbl.set_padding(Thickness::new(8.0, 0.0, 0.0, 0.0));
        cb_lbl.set_background(Some(p.transparent.clone()));
        cb.set_content(Some(Control::boxed(&cb_lbl)));
        Canvas::set_left(&cb, CHECK_X - 920.0);
        Canvas::set_top(&cb, CHECK_TOP - 216.0 + k as f64 * CHECK_STRIDE);
        {
            let st = state.clone();
            let cb_weak = cb.downgrade();
            cb.add_handler(
                ToggleButton::is_checked_changed_event(),
                move |_, _| {
                    if let Some(cb_ref) = cb_weak.upgrade() {
                        let checked = cb_ref.is_checked().unwrap_or(false);
                        if st.shown.borrow()[k] != checked {
                            st.shown.borrow_mut()[k] = checked;
                            apply_order_filters(&st);
                        }
                    }
                }
            );
        }
        canvas.children().add(cb.clone().upcast::<Control>());
        checkboxes.push(cb);
    }

    // Compare row: label at (20, 412 - 216 = 196), switch at (1196 - 920 = 276, 415 - 216 = 199).
    let cmp_lbl = make_text(COMPARE_LABEL, FONT_SIZE, FontWeight::Normal, &p.text);
    Canvas::set_left(&cmp_lbl, 20.0);
    Canvas::set_top(&cmp_lbl, COMPARE_Y - 216.0 + 4.0);
    canvas.children().add(cmp_lbl.upcast::<Control>());

    let compare_sw = make_compact_switch(p, state.compare.get());
    Canvas::set_left(&compare_sw, SWITCH_X - 920.0);
    Canvas::set_top(&compare_sw, SWITCH_Y - 216.0);
    {
        let st = state.clone();
        let sw_weak = compare_sw.downgrade();
        compare_sw.add_handler(
            ToggleButton::is_checked_changed_event(),
            move |_, _| {
                if let Some(sw_ref) = sw_weak.upgrade() {
                    let on = sw_ref.is_checked().unwrap_or(false);
                    if st.compare.replace(on) != on {
                        update_chart(&st);
                    }
                }
            }
        );
    }
    canvas.children().add(compare_sw.clone().upcast::<Control>());

    // Reset (secondary) at x 1024..1124 (card 104), Apply (primary) at x 1136..1236 (card 216), y 480 (card 264).
    let reset_btn = Button::new();
    reset_btn.set_width(BUTTON_WIDTH);
    reset_btn.set_height(CONTROL_HEIGHT);
    reset_btn.set_corner_radius(CornerRadius::uniform(8.0));
    reset_btn.set_background(Some(p.secondary_bg.clone()));
    reset_btn.set_border_brush(Some(p.secondary_border.clone()));
    reset_btn.set_border_thickness(Thickness::uniform(1.0));
    reset_btn.set_padding(Thickness::uniform(0.0));
    reset_btn.set_content(Some(Control::boxed(&make_text(
        RESET_LABEL,
        FONT_SIZE,
        FontWeight::SemiBold,
        &p.text,
    ))));
    Canvas::set_left(&reset_btn, RESET_X - 920.0);
    Canvas::set_top(&reset_btn, BUTTONS_Y - 216.0);
    {
        let st = state.clone();
        reset_btn.add_handler(
            Button::click_event(),
            move |_, _| reset_filters(&st)
        );
    }
    canvas.children().add(reset_btn.upcast::<Control>());

    let apply_btn = Button::new();
    apply_btn.set_width(BUTTON_WIDTH);
    apply_btn.set_height(CONTROL_HEIGHT);
    apply_btn.set_corner_radius(CornerRadius::uniform(8.0));
    apply_btn.set_background(Some(p.primary.clone()));
    apply_btn.set_padding(Thickness::uniform(0.0));
    apply_btn.set_content(Some(Control::boxed(&make_text(
        APPLY_LABEL,
        FONT_SIZE,
        FontWeight::SemiBold,
        &p.primary_text,
    ))));
    Canvas::set_left(&apply_btn, APPLY_X - 920.0);
    Canvas::set_top(&apply_btn, BUTTONS_Y - 216.0);
    canvas.children().add(apply_btn.upcast::<Control>());

    card.set_child(Some(canvas.upcast::<Control>()));
    (card, checkboxes.try_into().unwrap(), compare_sw)
}

fn build_orders_card(
    state: &Rc<AppState>,
) -> (Ref<Border>, Ref<TextBlock>, Ref<StackPanel>, Vec<Ref<Control>>, Vec<usize>) {
    let p = &state.palette;
    let card = Border::new();
    card.set_corner_radius(CornerRadius::uniform(CARD_RADIUS));
    card.set_background(Some(p.card_bg.clone()));
    card.set_box_shadow(p.shadow_card.clone());

    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Vertical);

    // Header (44px, TABLE_HEADER_BG, top corner radius 12, 1px bottom RULE).
    let header = Border::new();
    header.set_height(TABLE_HEADER_HEIGHT);
    header.set_corner_radius(CornerRadius::new(CARD_RADIUS, CARD_RADIUS, 0.0, 0.0));
    header.set_background(Some(p.table_header_bg.clone()));
    header.set_border_brush(Some(p.rule.clone()));
    header.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));

    let hcanvas = Canvas::new();
    let col_xs = [COL_ORDER, COL_CUSTOMER, COL_STATUS, COL_PROGRESS];
    for (idx, &x) in col_xs.iter().enumerate() {
        let lbl = make_text(COLUMNS[idx], 12.0, FontWeight::SemiBold, &p.muted);
        lbl.set_height(TABLE_HEADER_HEIGHT - 1.0);
        lbl.set_vertical_alignment(VerticalAlignment::Center);
        Canvas::set_left(&lbl, x);
        Canvas::set_top(&lbl, 0.0);
        hcanvas.children().add(lbl.upcast::<Control>());
    }

    // Clickable AMOUNT sort target over x = SORT_X .. SORT_X + SORT_WIDTH (848..968).
    let sort_box = Border::new();
    sort_box.set_width(SORT_WIDTH);
    sort_box.set_height(TABLE_HEADER_HEIGHT - 1.0);
    sort_box.set_background(Some(p.transparent.clone()));
    let sort_lbl = make_text(
        COLUMNS[SORT_COLUMN],
        12.0,
        FontWeight::SemiBold,
        if state.sorted.get() { &p.primary } else { &p.muted },
    );
    sort_lbl.set_horizontal_alignment(HorizontalAlignment::Right);
    sort_lbl.set_vertical_alignment(VerticalAlignment::Center);
    sort_box.set_child(Some(sort_lbl.clone().upcast::<Control>()));
    Canvas::set_left(&sort_box, SORT_X);
    Canvas::set_top(&sort_box, 0.0);
    {
        let st = state.clone();
        sort_box.add_handler(
            InputElement::pointer_pressed_event(),
            move |_, e| {
                e.set_handled(true);
                let next = !st.sorted.get();
                st.sorted.set(next);
                apply_order_sort(&st);
            }
        );
    }
    hcanvas.children().add(sort_box.upcast::<Control>());
    header.set_child(Some(hcanvas.upcast::<Control>()));
    stack.children().add(header.upcast::<Control>());

    // Rows panel: ALL `--rows` real order rows (no virtualization).
    let rows_panel = StackPanel::new();
    rows_panel.set_orientation(Orientation::Vertical);
    let mut row_controls = Vec::with_capacity(state.orders.len());
    let shown = *state.shown.borrow();
    let search = state.search.borrow().clone();
    for ord in &state.orders {
        let row = build_order_row(p, ord, COL_AMOUNT_END);
        if !visible(ord, &shown, &search) {
            row.set_is_visible(false);
        }
        row_controls.push(row.upcast::<Control>());
    }
    let mut row_pos_by_id = vec![0usize; state.orders.len()];
    if state.sorted.get() {
        let indices = list_order(state.orders.len(), true);
        let ordered: Vec<Ref<Control>> = indices
            .iter()
            .enumerate()
            .map(|(pos, &idx)| {
                row_pos_by_id[idx as usize] = pos;
                row_controls[idx as usize].clone()
            })
            .collect();
        rows_panel.children().add_range(ordered);
    } else {
        for (pos, slot) in row_pos_by_id.iter_mut().enumerate() {
            *slot = pos;
        }
        rows_panel.children().add_range(row_controls.clone());
    }
    stack.children().add(rows_panel.clone().upcast::<Control>());

    card.set_child(Some(stack.upcast::<Control>()));
    (card, sort_lbl, rows_panel, row_controls, row_pos_by_id)
}

/// Control handles for a single 52px order row so virtualized `ListBox` templates can recycle
/// existing rows in-place without recreating 11 controls on every scrolled item.
pub struct OrderRowParts {
    pub root: Ref<Border>,
    num: Ref<TextBlock>,
    avatar: Ref<Border>,
    initials: Ref<TextBlock>,
    customer: Ref<TextBlock>,
    pill: Ref<Border>,
    status_label: Ref<TextBlock>,
    fill: Ref<Border>,
    amount: Ref<TextBlock>,
}

impl OrderRowParts {
    /// Updates every data-bound visual in this recycled order row in-place.
    pub fn bind(&self, p: &Rc<Palette>, ord: &Order) {
        self.num.set_text(Some(&ord.number_text()));
        self.avatar.set_background(Some(p.avatars[(ord.id * 5) % p.avatars.len()].clone()));
        self.initials.set_text(Some(&ord.initials));
        self.customer.set_text(Some(&ord.customer));
        let si = ord.status.filter_row();
        self.pill.set_background(Some(p.status_bg[si].clone()));
        self.status_label.set_text(Some(ord.status.label()));
        self.status_label.set_foreground(Some(p.status_fg[si].clone()));
        self.fill.set_width(PROGRESS_WIDTH * (ord.progress as f64 / 100.0));
        self.amount.set_text(Some(&ord.amount()));
    }
}

/// Builds a single 52px order row and returns handles to its mutable parts for recycling.
pub fn build_order_row_parts(p: &Rc<Palette>, ord: &Order, amount_end_x: f64) -> OrderRowParts {
    let row = Border::new();
    row.set_height(ORDER_ROW_HEIGHT);
    row.set_background(Some(p.card_bg.clone()));
    row.set_border_brush(Some(p.row_rule.clone()));
    row.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));

    let c = Canvas::new();

    // Order number
    let num = make_text(&ord.number_text(), FONT_SIZE, FontWeight::Normal, &p.muted);
    num.set_height(ORDER_ROW_HEIGHT - 1.0);
    num.set_vertical_alignment(VerticalAlignment::Center);
    Canvas::set_left(&num, COL_ORDER);
    Canvas::set_top(&num, 0.0);
    c.children().add(num.clone().upcast::<Control>());

    // Avatar circle + customer name
    let av = Border::new();
    av.set_width(AVATAR);
    av.set_height(AVATAR);
    av.set_corner_radius(CornerRadius::uniform(AVATAR * 0.5));
    av.set_background(Some(p.avatars[(ord.id * 5) % p.avatars.len()].clone()));
    let init = make_text(&ord.initials, 11.0, FontWeight::SemiBold, &p.primary_text);
    init.set_horizontal_alignment(HorizontalAlignment::Center);
    init.set_vertical_alignment(VerticalAlignment::Center);
    av.set_child(Some(init.clone().upcast::<Control>()));
    Canvas::set_left(&av, COL_CUSTOMER);
    Canvas::set_top(&av, (ORDER_ROW_HEIGHT - 1.0 - AVATAR) * 0.5);
    c.children().add(av.clone().upcast::<Control>());

    let cust = make_text(&ord.customer, FONT_SIZE, FontWeight::Normal, &p.text);
    cust.set_height(ORDER_ROW_HEIGHT - 1.0);
    cust.set_vertical_alignment(VerticalAlignment::Center);
    Canvas::set_left(&cust, COL_CUSTOMER + 40.0);
    Canvas::set_top(&cust, 0.0);
    c.children().add(cust.clone().upcast::<Control>());

    // Status pill
    let si = ord.status.filter_row();
    let pill = Border::new();
    pill.set_height(22.0);
    pill.set_corner_radius(CornerRadius::uniform(11.0));
    pill.set_padding(Thickness::symmetric(10.0, 0.0));
    pill.set_background(Some(p.status_bg[si].clone()));
    let st_lbl = make_text(ord.status.label(), 12.0, FontWeight::SemiBold, &p.status_fg[si]);
    st_lbl.set_vertical_alignment(VerticalAlignment::Center);
    pill.set_child(Some(st_lbl.clone().upcast::<Control>()));
    Canvas::set_left(&pill, COL_STATUS);
    Canvas::set_top(&pill, (ORDER_ROW_HEIGHT - 1.0 - 22.0) * 0.5);
    c.children().add(pill.clone().upcast::<Control>());

    // Progress bar (120x6 track + fill)
    let track = Border::new();
    track.set_width(PROGRESS_WIDTH);
    track.set_height(PROGRESS_HEIGHT);
    track.set_corner_radius(CornerRadius::uniform(3.0));
    track.set_background(Some(p.track.clone()));
    let fill = Border::new();
    fill.set_width(PROGRESS_WIDTH * (ord.progress as f64 / 100.0));
    fill.set_height(PROGRESS_HEIGHT);
    fill.set_corner_radius(CornerRadius::uniform(3.0));
    fill.set_background(Some(p.primary.clone()));
    fill.set_horizontal_alignment(HorizontalAlignment::Left);
    track.set_child(Some(fill.clone().upcast::<Control>()));
    Canvas::set_left(&track, COL_PROGRESS);
    Canvas::set_top(&track, (ORDER_ROW_HEIGHT - 1.0 - PROGRESS_HEIGHT) * 0.5);
    c.children().add(track.upcast::<Control>());

    // Right-aligned amount ending at amount_end_x
    let amt = make_text(&ord.amount(), FONT_SIZE, FontWeight::SemiBold, &p.text);
    amt.set_width(SORT_WIDTH);
    amt.set_height(ORDER_ROW_HEIGHT - 1.0);
    amt.set_horizontal_alignment(HorizontalAlignment::Right);
    amt.set_vertical_alignment(VerticalAlignment::Center);
    Canvas::set_left(&amt, amount_end_x - SORT_WIDTH);
    Canvas::set_top(&amt, 0.0);
    c.children().add(amt.clone().upcast::<Control>());

    row.set_child(Some(c.upcast::<Control>()));

    // Immediate pointer-over hover color (ROW_HOVER -> CARD_BG).
    // Use WeakRef so detached rows are freed immediately on page switch instead of forming an Rc cycle.
    {
        let hover = p.row_hover.clone();
        let row_weak = row.downgrade();
        row.add_handler(
            InputElement::pointer_entered_event(),
            move |_, _| {
                if let Some(row_ref) = row_weak.upgrade() {
                    row_ref.set_background(Some(hover.clone()));
                }
            }
        );
    }
    {
        let normal = p.card_bg.clone();
        let row_weak = row.downgrade();
        row.add_handler(
            InputElement::pointer_exited_event(),
            move |_, _| {
                if let Some(row_ref) = row_weak.upgrade() {
                    row_ref.set_background(Some(normal.clone()));
                }
            }
        );
    }

    OrderRowParts {
        root: row,
        num,
        avatar: av,
        initials: init,
        customer: cust,
        pill,
        status_label: st_lbl,
        fill,
        amount: amt,
    }
}

/// Builds a single 52px order row used by both `app` and `list` scenarios.
pub fn build_order_row(p: &Rc<Palette>, ord: &Order, amount_end_x: f64) -> Ref<Border> {
    build_order_row_parts(p, ord, amount_end_x).root
}

fn build_messages_page(state: &Rc<AppState>) -> Ref<Control> {
    let p = &state.palette;
    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Vertical);
    stack.set_spacing(MESSAGE_GAP);
    stack.set_margin(Thickness::uniform(CONTENT_PADDING));

    let mut cards = Vec::with_capacity(state.messages_data.len());
    for (i, msg) in state.messages_data.iter().enumerate() {
        let card = Border::new();
        card.set_corner_radius(CornerRadius::uniform(CARD_RADIUS));
        card.set_background(Some(p.card_bg.clone()));
        card.set_padding(Thickness::symmetric(MESSAGE_PADDING_H, MESSAGE_PADDING_V));
        card.set_box_shadow(p.shadow_card.clone());

        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("48,*").unwrap());

        let av = Border::new();
        av.set_width(MESSAGE_AVATAR);
        av.set_height(MESSAGE_AVATAR);
        av.set_corner_radius(CornerRadius::uniform(MESSAGE_AVATAR * 0.5));
        av.set_background(Some(p.avatars[(i * 3) % p.avatars.len()].clone()));
        av.set_vertical_alignment(VerticalAlignment::Top);
        av.set_horizontal_alignment(HorizontalAlignment::Left);
        let init = make_text(&msg.initials, 13.0, FontWeight::SemiBold, &p.primary_text);
        init.set_horizontal_alignment(HorizontalAlignment::Center);
        init.set_vertical_alignment(VerticalAlignment::Center);
        av.set_child(Some(init.upcast::<Control>()));
        Grid::set_column(&av, 0);
        grid.children().add(av.upcast::<Control>());

        let body_col = StackPanel::new();
        body_col.set_orientation(Orientation::Vertical);
        body_col.set_spacing(4.0);

        let meta = StackPanel::new();
        meta.set_orientation(Orientation::Horizontal);
        meta.set_spacing(8.0);
        let author = make_text(&msg.author, FONT_SIZE, FontWeight::SemiBold, &p.text);
        author.set_line_height(MESSAGE_LINE);
        let time = make_text(&msg.time, 13.0, FontWeight::Normal, &p.muted);
        time.set_line_height(MESSAGE_LINE);
        meta.children().add(author.upcast::<Control>());
        meta.children().add(time.upcast::<Control>());
        body_col.children().add(meta.upcast::<Control>());

        let body = make_text(&msg.body, FONT_SIZE, FontWeight::Normal, &p.text);
        body.set_text_wrapping(TextWrapping::Wrap);
        body.set_line_height(MESSAGE_LINE);
        body_col.children().add(body.upcast::<Control>());

        Grid::set_column(&body_col, 1);
        grid.children().add(body_col.upcast::<Control>());

        card.set_child(Some(grid.upcast::<Control>()));
        cards.push(card.upcast::<Control>());
    }
    stack.children().add_range(cards);
    stack.upcast::<Control>()
}

fn build_empty_page(state: &Rc<AppState>) -> Ref<Control> {
    let p = &state.palette;
    let lbl = make_text(EMPTY_LABEL, FONT_SIZE, FontWeight::Normal, &p.muted);
    lbl.set_horizontal_alignment(HorizontalAlignment::Center);
    lbl.set_margin(Thickness::new(0.0, EMPTY_TOP, 0.0, 0.0));
    lbl.upcast::<Control>()
}

fn update_chart(state: &Rc<AppState>) {
    let Some(ov) = state.overview.borrow().as_ref().map(|o| {
        (
            o.segment_buttons.clone(),
            o.segment_labels.clone(),
            o.bars_current.clone(),
            o.bars_previous.clone(),
        )
    }) else {
        return;
    };
    let p = &state.palette;
    let series = state.series.get();
    let compare = state.compare.get();
    let baseline_y = PLOT_BOTTOM - 216.0;

    for s in 0..3 {
        if s == series {
            ov.0[s].set_background(Some(p.card_bg.clone()));
            ov.0[s].set_box_shadow(p.shadow_small.clone());
            ov.1[s].set_foreground(Some(p.text.clone()));
        } else {
            ov.0[s].set_background(Some(p.transparent.clone()));
            ov.0[s].set_box_shadow(BoxShadows::default());
            ov.1[s].set_foreground(Some(p.muted.clone()));
        }
    }
    for i in 0..CHART_BARS {
        let slot_x = 20.0 + i as f64 * CHART_SLOT;
        let prev_h = previous_height(series, i);
        ov.3[i].set_height(prev_h);
        ov.3[i].set_is_visible(compare);
        Canvas::set_top(&ov.3[i], baseline_y - prev_h);

        let cur_h = bar_height(series, i);
        ov.2[i].set_width(if compare { 8.0 } else { 17.0 });
        ov.2[i].set_height(cur_h);
        Canvas::set_left(&ov.2[i], if compare { slot_x + 13.0 } else { slot_x + 4.0 });
        Canvas::set_top(&ov.2[i], baseline_y - cur_h);
    }
}

fn apply_order_filters(state: &Rc<AppState>) {
    let ov_borrow = state.overview.borrow();
    let Some(ov) = ov_borrow.as_ref() else {
        return;
    };
    let shown = *state.shown.borrow();
    let search = state.search.borrow();
    for (ord, ctrl) in state.orders.iter().zip(ov.row_controls.iter()) {
        let want = visible(ord, &shown, &search);
        if ctrl.is_visible() != want {
            ctrl.set_is_visible(want);
        }
    }
}

fn apply_order_sort(state: &Rc<AppState>) {
    let ov_borrow = state.overview.borrow();
    let Some(ov) = ov_borrow.as_ref() else {
        return;
    };
    let sorted = state.sorted.get();
    ov.sort_label.set_foreground(Some(if sorted {
        state.palette.primary.clone()
    } else {
        state.palette.muted.clone()
    }));
    let indices = list_order(state.orders.len(), sorted);
    let mut pos_by_id = ov.row_pos_by_id.borrow_mut();
    let perm: Vec<usize> = indices.iter().map(|&id| pos_by_id[id as usize]).collect();
    for (new_pos, &id) in indices.iter().enumerate() {
        pos_by_id[id as usize] = new_pos;
    }
    drop(pos_by_id);
    ov.rows_panel.reorder_children(&perm);
}

fn reset_filters(state: &Rc<AppState>) {
    *state.shown.borrow_mut() = [true; 4];
    state.compare.set(false);
    state.series.set(0);
    state.search.borrow_mut().clear();
    if let Some(sb) = state.search_box.borrow().as_ref() {
        sb.set_text(Some(""));
    }
    if let Some(ov) = state.overview.borrow().as_ref() {
        for cb in &ov.checkboxes {
            cb.set_is_checked(Some(true));
        }
        ov.compare_switch.set_is_checked(Some(false));
    }
    update_chart(state);
    apply_order_filters(state);
}

fn set_live(state: &Rc<AppState>, on: bool) {
    state.live.set(on);
    if let Some(spinner) = state.spinner_box.borrow().as_ref() {
        spinner.set_is_visible(on);
    }
    if !on {
        if let Some(timer) = state.live_timer.borrow_mut().take() {
            timer.stop();
        }
        state.live_tick.set(0);
        *state.live_started.borrow_mut() = None;
        if let Some(ov) = state.overview.borrow().as_ref() {
            for k in 0..KPI_COUNT {
                ov.kpi_values[k].set_text(Some(KPIS[k].value));
            }
        }
        return;
    }
    *state.live_started.borrow_mut() = Some(Instant::now());
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_millis(16));
    let st = state.clone();
    timer.tick(move |_| {
        if !st.live.get() {
            return;
        }
        let elapsed_ms = st
            .live_started
            .borrow()
            .map(|s| s.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let angle = (elapsed_ms % SPINNER_PERIOD_MS as f64) / SPINNER_PERIOD_MS as f64 * 360.0;
        if let Some(rot) = st.spinner_rotate.borrow().as_ref() {
            rot.set_angle(angle);
        }
        let tick = (elapsed_ms as u64 / LIVE_INTERVAL_MS) + 1;
        if tick != st.live_tick.get() {
            st.live_tick.set(tick);
            if let Some(ov) = st.overview.borrow().as_ref() {
                for k in 0..KPI_COUNT {
                    ov.kpi_values[k].set_text(Some(&kpi_value(k, tick)));
                }
            }
        }
    });
    timer.start();
    *state.live_timer.borrow_mut() = Some(timer);
}
