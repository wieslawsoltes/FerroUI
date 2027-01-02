//! How a show is set up (`p:showPr`).

use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::{Element, Ns};

/// For whom a show is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowKind {
    /// A speaker shows it on a full screen.
    #[default]
    Presented,
    /// Someone looks at it in a window.
    Browsed,
    /// It runs by itself, and a click does nothing but follow links.
    Kiosk,
}

/// The slides of a show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowSlides {
    #[default]
    All,
    /// From one slide to another one, counted from 1.
    Range(u32, u32),
    /// A custom show by its identifier.
    Custom(u32),
}

/// The settings of a show.
#[derive(Clone, Debug, PartialEq)]
pub struct ShowSettings {
    pub kind: ShowKind,
    pub slides: ShowSlides,
    pub is_looped: bool,
    pub has_narration: bool,
    pub has_animation: bool,
    /// Whether slides advance by themselves after the time they say.
    pub uses_timings: bool,
    /// The color of the pen; red when there is none.
    pub pen: Option<DrawingColor>,
    /// The element as it was, for what has no field here.
    pub(crate) element: Option<Box<Element>>,
}

impl Default for ShowSettings {
    fn default() -> Self {
        Self {
            kind: ShowKind::Presented,
            slides: ShowSlides::All,
            is_looped: false,
            has_narration: true,
            has_animation: true,
            uses_timings: true,
            pen: None,
            element: None,
        }
    }
}

const ORDER: [&str; 8] = ["present", "browse", "kiosk", "sldAll", "sldRg", "custShow", "penClr", "extLst"];

impl ShowSettings {
    /// Reads `p:showPr`.
    pub fn read(element: &Element) -> Self {
        let number = |element: &Element, name: &str| element.attr(name)?.trim().parse::<u32>().ok();
        let slides = if let Some(range) = element.child_local("sldRg") {
            let start = number(range, "st").unwrap_or(1);
            ShowSlides::Range(start, number(range, "end").unwrap_or(start))
        } else if let Some(show) = element.child_local("custShow") {
            number(show, "id").map_or(ShowSlides::All, ShowSlides::Custom)
        } else {
            ShowSlides::All
        };
        Self {
            kind: if element.child_local("kiosk").is_some() {
                ShowKind::Kiosk
            } else if element.child_local("browse").is_some() {
                ShowKind::Browsed
            } else {
                ShowKind::Presented
            },
            slides,
            is_looped: element.flag("loop").unwrap_or(false),
            has_narration: element.flag("showNarration").unwrap_or(false),
            has_animation: element.flag("showAnimation").unwrap_or(true),
            uses_timings: element.flag("useTimings").unwrap_or(true),
            pen: element.child_local("penClr").and_then(DrawingColor::find),
            element: Some(Box::new(element.clone())),
        }
    }

    pub fn write(&self) -> Element {
        let p = |local: &str| Element::new(Ns::P, local);
        let mut element = self.element.as_deref().cloned().unwrap_or_else(|| p("showPr"));
        element.put_flag("loop", self.is_looped.then_some(true));
        element.put_flag("showNarration", self.has_narration.then_some(true));
        element.put_flag("showAnimation", (!self.has_animation).then_some(false));
        element.put_flag("useTimings", (!self.uses_timings).then_some(false));
        let kind = match self.kind {
            ShowKind::Presented => "present",
            ShowKind::Browsed => "browse",
            ShowKind::Kiosk => "kiosk",
        };
        if element.child_local(kind).is_none() {
            set_child(&mut element, &ORDER, &["present", "browse", "kiosk"], Some(p(kind)));
        }
        let slides = match self.slides {
            ShowSlides::All => p("sldAll"),
            ShowSlides::Range(start, end) => {
                p("sldRg").with_attr("st", start.to_string()).with_attr("end", end.to_string())
            }
            ShowSlides::Custom(id) => p("custShow").with_attr("id", id.to_string()),
        };
        set_child(&mut element, &ORDER, &["sldAll", "sldRg", "custShow"], Some(slides));
        let pen = self.pen.as_ref().map(|pen| p("penClr").with_child(pen.write()));
        set_child(&mut element, &ORDER, &["penClr"], pen);
        element
    }
}
