//! The options of axes, markers and bars.

use super::parts::{default_properties, EMPTY_TEXT};
use super::{child_or, child_or_new, child_value, flag, parse_id, put, put_or_remove, remove, val, ChartEditor};
use crate::draw::Part;
use crate::looks;
use crate::model::{BarShape, Crossing, MarkerSymbol, TickLabels, TickMark, DISPLAY_UNITS};
use ferroui_drawingml::xml::Named;
use ferroui_openxml::xml::Element;
use ferroui_openxml::Ns;

/// What an axis shows beside its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisMarks {
    pub major: TickMark,
    pub minor: TickMark,
    pub labels: TickLabels,
}

/// By what the numbers of an axis are divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisUnit {
    /// One of [`DISPLAY_UNITS`], by its name in the file, such as `thousands`.
    Named(&'static str),
    /// Another number, which is greater than 0.
    Custom(f64),
}

impl ChartEditor<'_> {
    /// Sets where the marks and the labels of an axis are.
    pub fn set_marks(&mut self, id: u32, marks: AxisMarks) -> bool {
        let Some(axis) = self.axis(id) else { return false };
        put(axis, val("majorTickMark", marks.major.name()));
        put(axis, val("minorTickMark", marks.minor.name()));
        put(axis, val("tickLblPos", marks.labels.name()));
        self.finish();
        true
    }

    /// Divides the numbers of an axis, and says so beside it with `has_label`.
    pub fn set_display_unit(&mut self, id: u32, unit: Option<AxisUnit>, has_label: bool) -> bool {
        let Some(axis) = self.axis(id).filter(|axis| axis.local == "valAx") else { return false };
        let known = match unit {
            None => {
                remove(axis, "dispUnits");
                self.finish();
                return true;
            }
            Some(AxisUnit::Named(name)) if DISPLAY_UNITS.iter().any(|unit| unit.0 == name) => val("builtInUnit", name),
            Some(AxisUnit::Custom(number)) if number.is_finite() && number > 0.0 => val("custUnit", number.to_string()),
            Some(_) => return false,
        };
        let units = child_or_new(axis, "dispUnits");
        remove(units, "builtInUnit");
        remove(units, "custUnit");
        put(units, known);
        if !has_label {
            remove(units, "dispUnitsLbl");
        } else if units.child(Ns::C, "dispUnitsLbl").is_none() {
            put(units, Element::new(Ns::C, "dispUnitsLbl").with_child(Element::new(Ns::C, "layout")));
        }
        self.finish();
        true
    }

    /// Sets where the other axis crosses this one.
    pub fn set_crossing(&mut self, id: u32, crossing: Crossing) -> bool {
        // The other axis has it, as where it is itself.
        let Some(other) = self.axis(id).and_then(|axis| child_value(axis, "crossAx").and_then(parse_id)) else {
            return false;
        };
        let Some(axis) = self.axis(other) else { return false };
        let (name, text) = match crossing {
            Crossing::Automatic => ("crosses", "autoZero".to_owned()),
            Crossing::Minimum => ("crosses", "min".to_owned()),
            Crossing::Maximum => ("crosses", "max".to_owned()),
            Crossing::At(at) if at.is_finite() => ("crossesAt", at.to_string()),
            Crossing::At(_) => return false,
        };
        remove(axis, "crosses");
        remove(axis, "crossesAt");
        put(axis, val(name, text));
        self.finish();
        true
    }

    /// How many categories there are from one label of an axis to the next, and how far the labels are
    /// from the axis in percent of the usual distance.
    pub fn set_category_labels(&mut self, id: u32, skip: Option<u32>, offset: f64) -> bool {
        let Some(axis) = self.axis(id).filter(|axis| matches!(&*axis.local, "catAx" | "dateAx")) else { return false };
        if axis.local == "catAx" {
            put_or_remove(axis, "tickLblSkip", skip.filter(|skip| *skip > 0).map(|skip| val("tickLblSkip", skip.to_string())));
        }
        put(axis, val("lblOffset", offset.clamp(0.0, 1000.0).round().to_string()));
        self.finish();
        true
    }

    /// Gives the points of a series, or one of them, a mark. Without a symbol it is the automatic one,
    /// and its size is from 2 to 72 points.
    pub fn set_marker(&mut self, part: Part, symbol: Option<MarkerSymbol>, size: Option<f64>) -> bool {
        let Some((group, series)) = part.series() else { return false };
        let number = self.series_number(group, series);
        if !self.series_mut(number).is_some_and(|(kind, _)| kind.allows("marker")) {
            return false;
        }
        let has_marks = symbol != Some(MarkerSymbol::None);
        let done = self.format_marker(part, |marker| {
            put_or_remove(marker, "symbol", symbol.map(|symbol| val("symbol", symbol.name())));
            let size = size.filter(|_| has_marks).map(|size| val("size", size.clamp(2.0, 72.0).round().to_string()));
            put_or_remove(marker, "size", size);
        });
        // A line chart without any marks says that by itself.
        if done && has_marks {
            if let Some(group) = self.groups_mut().nth(group).filter(|group| group.local == "lineChart") {
                put(group, flag("marker", true));
            }
            self.finish();
        }
        done
    }

    /// Draws the line of a series as a curve through its points.
    pub fn set_smooth(&mut self, series: usize, is_smooth: bool) -> bool {
        let Some((kind, series)) = self.series_mut(series) else { return false };
        if !kind.allows("smooth") {
            return false;
        }
        put(series, flag("smooth", is_smooth));
        self.finish();
        true
    }

    /// Gives the bars of a series with depth a shape, or those of all.
    pub fn set_bar_shape(&mut self, series: Option<usize>, shape: BarShape) -> bool {
        let count = self.all_series().count();
        let mut is_done = false;
        for index in (0..count).filter(|index| series.is_none_or(|series| series == *index)) {
            if let Some((_, element)) = self.series_mut(index).filter(|(kind, _)| kind.allows("shape")) {
                put(element, val("shape", shape.name()));
                is_done = true;
            }
        }
        if series.is_none() {
            for group in self.groups_mut().filter(|group| group.local == "bar3DChart") {
                put(group, val("shape", shape.name()));
            }
        }
        if is_done {
            self.finish();
        }
        is_done
    }

    /// Draws the bubbles of a series as balls.
    pub fn set_bubble_depth(&mut self, series: usize, has_depth: bool) -> bool {
        let Some((kind, series)) = self.series_mut(series) else { return false };
        if !kind.allows("bubble3D") {
            return false;
        }
        put(series, flag("bubble3D", has_depth));
        self.finish();
        true
    }

    /// Changes the look of the texts of all labels of a series: `change` gets the properties that
    /// they start with (`a:defRPr`).
    pub fn format_labels(&mut self, series: usize, mut change: impl FnMut(&mut Element)) -> bool {
        let Some(labels) = self.series_mut(series).and_then(|(_, series)| series.child_mut(Ns::C, "dLbls")) else {
            return false;
        };
        for label in labels.elements_mut().filter(|child| child.local == "dLbl") {
            if let Some(body) = label.child_mut(Ns::C, "txPr") {
                default_properties(body, &mut change);
            }
        }
        default_properties(child_or(labels, "txPr", || looks::fragment(EMPTY_TEXT)), &mut change);
        self.finish();
        true
    }
}
