//! Exact geometry, color, data, and probe specification mirrored from `huacnlee/gui-bench`
//! (`apps/shared/dashboard.rs` and `runner/src/dashboard.rs`).
//!
//! Logical pixels at scale 1; colors as `0xrrggbb`.

#![allow(dead_code)]

use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use std::rc::Rc;

pub const WINDOW_WIDTH: f64 = 1280.0;
pub const WINDOW_HEIGHT: f64 = 800.0;

pub const SIDEBAR_WIDTH: f64 = 240.0;
pub const TOPBAR_HEIGHT: f64 = 64.0;
pub const CONTENT_PADDING: f64 = 24.0;
pub const GAP: f64 = 16.0;
pub const CARD_RADIUS: f64 = 12.0;
pub const CARD_PADDING: f64 = 20.0;

pub const LOGO_SIZE: f64 = 28.0;
pub const LOGO_RADIUS: f64 = 8.0;
pub const NAV_X: f64 = 12.0;
pub const NAV_WIDTH: f64 = 216.0;
pub const NAV_TOP: f64 = 80.0;
pub const NAV_HEIGHT: f64 = 40.0;
pub const NAV_STRIDE: f64 = 44.0;
pub const NAV_RADIUS: f64 = 8.0;
pub const NAV_ICON: f64 = 16.0;
pub const BADGE_ITEM: usize = 6;
pub const BADGE_COUNT: u32 = 3;
pub const USER_RULE_Y: f64 = 720.0;
pub const USER_AVATAR: f64 = 32.0;

pub const TOPBAR_TITLE_X: f64 = 264.0;
pub const SEARCH_X: f64 = 676.0;
pub const SEARCH_WIDTH: f64 = 280.0;
pub const CONTROL_HEIGHT: f64 = 36.0;
pub const EXPORT_X: f64 = 1100.0;
pub const EXPORT_WIDTH: f64 = 96.0;
pub const TOPBAR_AVATAR_X: f64 = 1220.0;

pub const KPI_COUNT: usize = 4;
pub const KPI_HEIGHT: f64 = 112.0;
pub const KPI_WIDTH: f64 = 236.0;
pub const SPARK_BARS: usize = 12;
pub const SPARK_BAR_WIDTH: f64 = 6.0;
pub const SPARK_STEP: f64 = 9.0;

pub const ROW2_HEIGHT: f64 = 320.0;
pub const CHART_WIDTH: f64 = 640.0;
pub const FILTERS_WIDTH: f64 = 336.0;

pub const SEGMENT_WIDTH: f64 = 64.0;
pub const SEGMENT_HEIGHT: f64 = 28.0;
pub const PLOT_X: f64 = 284.0;
pub const PLOT_TOP: f64 = 288.0;
pub const PLOT_BOTTOM: f64 = 516.0;
pub const CHART_BARS: usize = 24;
pub const CHART_SLOT: f64 = 25.0;
pub const GRID_LINES: [f64; 4] = [300.0, 354.0, 408.0, 462.0];

pub const CHECK_TOP: f64 = 272.0;
pub const CHECK_STRIDE: f64 = 32.0;
pub const CHECK_X: f64 = 940.0;
pub const CHECK_SIZE: f64 = 18.0;

pub const COMPARE_Y: f64 = 412.0;
pub const SWITCH_X: f64 = 1196.0;
pub const SWITCH_Y: f64 = 415.0;
pub const SWITCH_WIDTH: f64 = 40.0;
pub const SWITCH_HEIGHT: f64 = 22.0;

pub const BUTTONS_Y: f64 = 480.0;
pub const BUTTON_WIDTH: f64 = 100.0;
pub const RESET_X: f64 = 1024.0;
pub const APPLY_X: f64 = 1136.0;

pub const TABLE_TOP: f64 = 552.0;
pub const TABLE_HEADER_HEIGHT: f64 = 44.0;
pub const ORDER_ROW_HEIGHT: f64 = 52.0;
pub const COL_ORDER: f64 = 24.0;
pub const COL_CUSTOMER: f64 = 140.0;
pub const COL_STATUS: f64 = 440.0;
pub const COL_PROGRESS: f64 = 600.0;
pub const COL_AMOUNT_END: f64 = 968.0;
pub const PROGRESS_WIDTH: f64 = 120.0;
pub const PROGRESS_HEIGHT: f64 = 6.0;
pub const AVATAR: f64 = 28.0;
pub const COLUMNS: [&str; 5] = ["ORDER", "CUSTOMER", "STATUS", "PROGRESS", "AMOUNT"];

pub const SORT_COLUMN: usize = 4;
pub const SORT_X: f64 = 848.0;
pub const SORT_WIDTH: f64 = 120.0;

pub const LIVE_X: f64 = 976.0;
pub const LIVE_Y: f64 = 21.0;
pub const LIVE_INTERVAL_MS: u64 = 100;
pub const SPINNER_X: f64 = 1040.0;
pub const SPINNER_SIZE: f64 = 24.0;
pub const SPINNER_RADIUS: f64 = 6.0;
pub const SPINNER_PERIOD_MS: u64 = 1000;

pub const MENU_X: f64 = 1100.0;
pub const MENU_Y: f64 = 54.0;
pub const MENU_WIDTH: f64 = 160.0;
pub const MENU_PADDING: f64 = 4.0;
pub const MENU_ITEM_HEIGHT: f64 = 36.0;

pub const MESSAGE_GAP: f64 = 12.0;
pub const MESSAGE_PADDING_V: f64 = 16.0;
pub const MESSAGE_PADDING_H: f64 = 20.0;
pub const MESSAGE_AVATAR: f64 = 36.0;
pub const MESSAGE_TEXT_X: f64 = 68.0;
pub const MESSAGE_LINE: f64 = 20.0;

pub const EMPTY_TOP: f64 = 72.0;
pub const LIST_ROWS_TOP: f64 = 44.0;
pub const FONT_SIZE: f64 = 14.0;
pub const TITLE_FONT: f64 = 16.0;

// ---- Colors -----------------------------------------------------------------------------------

pub const PAGE_BG: u32 = 0xf3f4f6;
pub const CARD_BG: u32 = 0xffffff;
pub const TEXT: u32 = 0x111827;
pub const MUTED: u32 = 0x6b7280;
pub const RULE: u32 = 0xe5e7eb;
pub const SHADOW: u32 = 0x111827;

pub const SIDEBAR_BG: u32 = 0x111827;
pub const SIDEBAR_TEXT: u32 = 0xd1d5db;
pub const SIDEBAR_MUTED: u32 = 0x9ca3af;
pub const SIDEBAR_RULE: u32 = 0x1f2937;
pub const NAV_ACTIVE: u32 = 0x1f2937;
pub const NAV_HOVER: u32 = 0x374151;
pub const NAV_ICON_COLOR: u32 = 0x4b5563;
pub const NAV_ICON_ACTIVE: u32 = 0x818cf8;
pub const LOGO: u32 = 0x6366f1;
pub const BADGE_BG: u32 = 0xef4444;

pub const TOPBAR_BG: u32 = 0xffffff;
pub const INPUT_BG: u32 = 0xf9fafb;
pub const INPUT_BORDER: u32 = 0xd1d5db;
pub const PRIMARY: u32 = 0x4f46e5;
pub const PRIMARY_TEXT: u32 = 0xffffff;
pub const SECONDARY_BG: u32 = 0xffffff;
pub const SECONDARY_BORDER: u32 = 0xd1d5db;
pub const USER_COLOR: u32 = 0xf59e0b;

pub const SPARK: u32 = 0xc7d2fe;
pub const UP_BG: u32 = 0xdcfce7;
pub const UP_TEXT: u32 = 0x166534;
pub const DOWN_BG: u32 = 0xfee2e2;
pub const DOWN_TEXT: u32 = 0x991b1b;

pub const SEGMENT_TRACK: u32 = 0xf3f4f6;
pub const GRID: u32 = 0xeef0f3;
pub const BAR: u32 = 0x6366f1;
pub const BAR_PREVIOUS: u32 = 0xc7d2fe;
pub const SWITCH_OFF: u32 = 0xd1d5db;

pub const TABLE_HEADER_BG: u32 = 0xf9fafb;
pub const ROW_RULE: u32 = 0xf3f4f6;
pub const ROW_HOVER: u32 = 0xeef2ff;
pub const TRACK: u32 = 0xe5e7eb;
pub const MENU_HOVER: u32 = 0xf3f4f6;

pub const AVATAR_COLORS: [u32; 8] = [
    0xf87171, 0xfb923c, 0xfbbf24, 0x34d399, 0x22d3ee, 0x60a5fa, 0xa78bfa, 0xf472b6,
];

#[inline]
pub fn rgb(hex: u32) -> Color {
    Color::from_rgb(((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8)
}

#[inline]
pub fn rgba(hex: u32, alpha: u8) -> Color {
    Color::from_argb(alpha, ((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8)
}

#[inline]
pub fn brush(hex: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(rgb(hex)))
}

// ---- Text & Data ------------------------------------------------------------------------------

pub const APP_NAME: &str = "Acme Analytics";
pub const PAGE_TITLE: &str = "Overview";
pub const USER_NAME: &str = "Ada Lovelace";
pub const USER_ROLE: &str = "Admin";
pub const USER_INITIALS: &str = "AL";
pub const SEARCH_PLACEHOLDER: &str = "Search customers";
pub const EXPORT_LABEL: &str = "Export";
pub const CHART_TITLE: &str = "Revenue";
pub const FILTERS_TITLE: &str = "Filters";
pub const COMPARE_LABEL: &str = "Compare to previous period";
pub const RESET_LABEL: &str = "Reset";
pub const APPLY_LABEL: &str = "Apply";
pub const LIVE_LABEL: &str = "Live updates";
pub const EMPTY_LABEL: &str = "Nothing here yet";
pub const MENU_ITEMS: [&str; 3] = ["Export CSV", "Export PDF", "Print"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scenario {
    App { count: usize },
    List { count: usize },
}

impl Scenario {
    pub fn title(self) -> &'static str {
        match self {
            Self::App { .. } => "gui-bench app",
            Self::List { .. } => "gui-bench list",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::App { .. } => "app",
            Self::List { .. } => "list",
        }
    }

    pub fn rows(self) -> usize {
        match self {
            Self::App { count } | Self::List { count } => count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Overview,
    Messages,
    Empty,
}

pub const MESSAGES_ITEM: usize = BADGE_ITEM;

pub fn page(item: usize) -> Page {
    match item {
        0 => Page::Overview,
        MESSAGES_ITEM => Page::Messages,
        _ => Page::Empty,
    }
}

pub const NAV_ITEMS: [&str; 9] = [
    "Overview", "Orders", "Customers", "Products", "Analytics", "Reports", "Messages", "Settings", "Help",
];

pub const SEGMENTS: [&str; 3] = ["Day", "Week", "Month"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kpi {
    pub label: &'static str,
    pub value: &'static str,
    pub delta: &'static str,
    pub up: bool,
    pub spark: [f64; SPARK_BARS],
}

pub const KPIS: [Kpi; KPI_COUNT] = [
    Kpi {
        label: "Total revenue",
        value: "$84,254",
        delta: "+12.4%",
        up: true,
        spark: [14.0, 18.0, 16.0, 22.0, 20.0, 26.0, 24.0, 30.0, 28.0, 34.0, 38.0, 44.0],
    },
    Kpi {
        label: "Active users",
        value: "2,431",
        delta: "+4.1%",
        up: true,
        spark: [20.0, 22.0, 18.0, 24.0, 26.0, 22.0, 28.0, 30.0, 26.0, 32.0, 30.0, 34.0],
    },
    Kpi {
        label: "Conversion",
        value: "3.28%",
        delta: "-0.6%",
        up: false,
        spark: [36.0, 34.0, 38.0, 30.0, 32.0, 28.0, 30.0, 24.0, 26.0, 22.0, 20.0, 18.0],
    },
    Kpi {
        label: "Avg. order",
        value: "$94.12",
        delta: "+1.9%",
        up: true,
        spark: [24.0, 26.0, 22.0, 28.0, 24.0, 30.0, 28.0, 26.0, 32.0, 30.0, 34.0, 32.0],
    },
];

pub fn kpi_value(k: usize, tick: u64) -> String {
    if tick == 0 {
        return KPIS[k].value.to_owned();
    }
    let step = (tick * 37 + k as u64 * 11) % 97;
    match k {
        0 => format!("${}", thousands(84_000 + step * 13)),
        1 => thousands(2_400 + step),
        2 => format!("{}.{:02}%", 3, step),
        _ => format!("${}.{:02}", 90 + step % 9, step),
    }
}

fn thousands(value: u64) -> String {
    let mut text = value.to_string();
    let mut at = text.len();
    while at > 3 {
        at -= 3;
        text.insert(at, ',');
    }
    text
}

pub fn bar_height(series: usize, i: usize) -> f64 {
    let wave = [0, 22, 48, 70, 88, 96, 90, 74, 52, 30, 12, 4];
    let base = wave[(i + series * 3) % wave.len()] as f64;
    let jitter = ((i * 37 + series * 53) % 41) as f64;
    40.0 + base + jitter + 20.0 * series as f64
}

pub fn previous_height(series: usize, i: usize) -> f64 {
    (bar_height(series, (i + 5) % CHART_BARS) * 0.8).round()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Paid,
    Refunded,
    Shipped,
    Pending,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::Paid, Status::Pending, Status::Shipped, Status::Refunded];

    pub fn label(self) -> &'static str {
        match self {
            Status::Paid => "Paid",
            Status::Refunded => "Refunded",
            Status::Shipped => "Shipped",
            Status::Pending => "Pending",
        }
    }

    pub fn colors(self) -> (u32, u32) {
        match self {
            Status::Paid => (0xdcfce7, 0x166534),
            Status::Refunded => (0xfee2e2, 0x991b1b),
            Status::Shipped => (0xdbeafe, 0x1e40af),
            Status::Pending => (0xfef3c7, 0x92400e),
        }
    }

    pub fn filter_row(self) -> usize {
        match self {
            Status::Paid => 0,
            Status::Pending => 1,
            Status::Shipped => 2,
            Status::Refunded => 3,
        }
    }
}

pub const FIRST_NAMES: [&str; 16] = [
    "Olivia", "Liam", "Emma", "Noah", "Ava", "Elias", "Mia", "Lucas", "Sofia", "Mateo", "Clara",
    "Jonas", "Lea", "Felix", "Hanna", "Theo",
];
pub const LAST_NAMES: [&str; 13] = [
    "Schmidt", "Garcia", "Nguyen", "Okafor", "Rossi", "Kowalski", "Silva", "Tanaka", "Dubois",
    "Moreau", "Larsen", "Novak", "Petrov",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: usize,
    pub number: u32,
    pub customer: String,
    pub customer_lower: String,
    pub initials: String,
    pub avatar: u32,
    pub status: Status,
    pub progress: u32,
    pub cents: u64,
}

impl Order {
    pub fn amount(&self) -> String {
        format!("${}.{:02}", thousands(self.cents / 100), self.cents % 100)
    }

    pub fn number_text(&self) -> String {
        format!("#{}", self.number)
    }
}

pub fn cents(i: usize) -> u64 {
    ((i as u64 * 7919) % 500_000) + 1_000
}

pub fn order(i: usize) -> Order {
    let first = FIRST_NAMES[(i * 7) % FIRST_NAMES.len()];
    let last = LAST_NAMES[(i * 5 + i / 3) % LAST_NAMES.len()];
    let status = [Status::Paid, Status::Refunded, Status::Shipped, Status::Pending][i % 4];
    let customer = format!("{first} {last}");
    let customer_lower = customer.to_ascii_lowercase();
    Order {
        id: i,
        number: 10200 + i as u32,
        customer,
        customer_lower,
        initials: format!("{}{}", &first[..1], &last[..1]),
        avatar: AVATAR_COLORS[(i * 5) % AVATAR_COLORS.len()],
        status,
        progress: ((i * 37) % 101) as u32,
        cents: cents(i),
    }
}

pub fn orders(count: usize) -> Vec<Order> {
    (0..count).map(order).collect()
}

pub fn list_order(count: usize, sorted: bool) -> Vec<u32> {
    if !sorted {
        return (0..count as u32).collect();
    }
    if count <= 1 {
        return (0..count as u32).collect();
    }
    // `cents(i)` lies in `1_000..=500_999` (< 2^19). Sort descending by `cents(i)` (breaking ties
    // by ascending original index `i`, matching `sort_by_key(|i| Reverse(cents(i)))`) using a
    // stable 2-pass LSD radix sort (10-bit low + 9-bit high = 6 KiB stack counts) in O(N).
    const LOW_BITS: u32 = 10;
    const LOW_RADIX: usize = 1 << LOW_BITS;
    const LOW_MASK: usize = LOW_RADIX - 1;
    const HIGH_RADIX: usize = 512;
    const MAX_KEY: u32 = 500_000 - 1;

    let mut counts_lo = [0u32; LOW_RADIX];
    let mut counts_hi = [0u32; HIGH_RADIX];
    for i in 0..count {
        let key = MAX_KEY - ((i as u64 * 7919) % 500_000) as u32;
        counts_lo[(key as usize) & LOW_MASK] += 1;
        counts_hi[(key as usize) >> LOW_BITS] += 1;
    }

    let mut sum = 0u32;
    for c in &mut counts_lo {
        let n = *c;
        *c = sum;
        sum += n;
    }
    let mut tmp = vec![0u32; count];
    for i in 0..count {
        let key = MAX_KEY - ((i as u64 * 7919) % 500_000) as u32;
        let b = (key as usize) & LOW_MASK;
        let pos = counts_lo[b] as usize;
        counts_lo[b] = (pos + 1) as u32;
        tmp[pos] = i as u32;
    }

    let mut sum = 0u32;
    for c in &mut counts_hi {
        let n = *c;
        *c = sum;
        sum += n;
    }
    let mut out = vec![0u32; count];
    for &idx in &tmp {
        let key = MAX_KEY - ((idx as u64 * 7919) % 500_000) as u32;
        let b = (key as usize) >> LOW_BITS;
        let pos = counts_hi[b] as usize;
        counts_hi[b] = (pos + 1) as u32;
        out[pos] = idx;
    }
    out
}

pub fn visible(order: &Order, shown: &[bool; 4], search_lower: &str) -> bool {
    shown[order.status.filter_row()]
        && (search_lower.is_empty() || order.customer_lower.contains(search_lower))
}

pub const SENTENCES: [&str; 12] = [
    "The export for last quarter is ready and I attached the summary to the ticket.",
    "Could you take another look at the numbers for the northern region before the call?",
    "We shipped the fix this morning.",
    "Refunds are up a little this week, mostly from one campaign that ran with the wrong price.",
    "Thanks, that works for me.",
    "I moved the review to Thursday so that everyone from the warehouse team can join us.",
    "The new dashboard loads much faster on the old laptops, which the support team noticed at once.",
    "Please confirm the address.",
    "Two orders are still waiting for the customs papers and should go out early next week.",
    "Let me know if anything is missing.",
    "Conversion went down after the redesign of the checkout, so we are testing the old layout again.",
    "Great work on the launch!",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub author: String,
    pub initials: String,
    pub avatar: u32,
    pub time: String,
    pub body: String,
}

pub fn message(i: usize) -> Message {
    let first = FIRST_NAMES[(i * 3 + 1) % FIRST_NAMES.len()];
    let last = LAST_NAMES[(i * 7 + 2) % LAST_NAMES.len()];
    let body = (0..=i % 3)
        .map(|k| SENTENCES[(i * 5 + k * 7) % SENTENCES.len()])
        .collect::<Vec<_>>()
        .join(" ");
    Message {
        author: format!("{first} {last}"),
        initials: format!("{}{}", &first[..1], &last[..1]),
        avatar: AVATAR_COLORS[(i * 3) % AVATAR_COLORS.len()],
        time: format!("{:02}:{:02}", 8 + (i / 6) % 10, (i * 7) % 60),
        body,
    }
}

pub fn messages(count: usize) -> Vec<Message> {
    (0..count).map(message).collect()
}

pub const CHROME_ELEMENTS: usize = 228;
pub const ORDER_ELEMENTS: usize = 11;

pub fn elements(count: usize) -> usize {
    CHROME_ELEMENTS + ORDER_ELEMENTS * count
}

// ---- Runner layout pixel checks & probe coordinates (from runner/src/dashboard.rs) ------------

pub const PARK: (f64, f64) = (500.0, 32.0);

pub const APP_CHECKS: [(i32, i32, u32); 9] = [
    (120, 600, 0x111827), // sidebar
    (600, 10, 0xffffff),  // top bar
    (252, 400, 0xf3f4f6), // content padding
    (700, 104, 0xffffff), // metric card
    (500, 250, 0xffffff), // chart card
    (1100, 574, 0xf9fafb), // orders header
    (1060, 674, 0xffffff), // plain order row
    (200, 232, 0x111827), // plain nav item
    (200, 100, 0x1f2937), // active nav item
];

pub const LIST_CHECKS: [(i32, i32, u32); 4] = [
    (1100, 22, 0xf9fafb),
    (560, 70, 0xffffff),
    (560, 122, 0xffffff),
    (560, 95, 0xf3f4f6),
];

pub const HOVER_NAV_AT: (f64, f64) = (120.0, 80.0 + 44.0 * 3.0 + 20.0);
pub const HOVER_NAV_AWAY: (f64, f64) = (120.0, 80.0 + 44.0 * 5.0 + 20.0);
pub const HOVER_ROW_AT: (f64, f64) = (760.0, 596.0 + 52.0 + 26.0);
pub const HOVER_ROW_AWAY: (f64, f64) = (760.0, 596.0 + 52.0 * 3.0 + 26.0);
pub const HOVER_LIST_ROW_AT: (f64, f64) = (760.0, 44.0 + 52.0 + 26.0);
pub const HOVER_LIST_ROW_AWAY: (f64, f64) = (760.0, 44.0 + 52.0 * 3.0 + 26.0);

pub const CLICK_COMPARE: (f64, f64) = (1216.0, 426.0);
pub const CLICK_FILTER: (f64, f64) = (949.0, 384.0);
pub const CLICK_SORT: (f64, f64) = (264.0 + 848.0 + 90.0, 552.0 + 22.0);
pub const CLICK_LIST_SORT: (f64, f64) = (1280.0 - 24.0 - 30.0, 22.0);
pub const CLICK_MENU: (f64, f64) = (1148.0, 32.0);
pub const NAV_OVERVIEW_PT: (f64, f64) = (120.0, 80.0 + 20.0);
pub const NAV_MESSAGES_PT: (f64, f64) = (120.0, 80.0 + 44.0 * 6.0 + 20.0);
pub const SEARCH_PT: (f64, f64) = (816.0, 32.0);
pub const LIVE_PT: (f64, f64) = (996.0, 32.0);
pub const SCROLL_POINTER: (f64, f64) = (760.0, 720.0);
