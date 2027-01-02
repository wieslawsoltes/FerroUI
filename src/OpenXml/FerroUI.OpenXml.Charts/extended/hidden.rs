//! The series that a chart of Office 2016 keeps and does not show. A treemap shows one series; those
//! that the chart had before it became one are still in the file, and come back with another kind.

use super::lower::{is_on, series_in};
use ferroui_openxml::{Element, Ns};

const REGION: [&str; 3] = ["chart", "plotArea", "plotAreaRegion"];

fn is_line(series: &Element) -> bool {
    series.attr("layoutId") == Some("paretoLine")
}

/// Which one of its series a chart shows that shows only one: the number among those with values.
fn shown(space: &Element) -> Option<usize> {
    let all: Vec<&Element> = series_in(space.path(Ns::CX, &REGION)?).filter(|series| !is_line(series)).collect();
    let shows_one = !matches!(all.first()?.attr("layoutId"), Some("boxWhisker" | "regionMap") | None);
    shows_one.then(|| all.iter().position(|series| !is_on(series, "hidden")).unwrap_or(0))
}

/// Shows one of the series with values, and its line of sums, or all of them.
fn show(space: &mut Element, wanted: Option<usize>) {
    let region = REGION.into_iter().try_fold(space, |element, name| element.child_mut(Ns::CX, name));
    let mut number = 0;
    let mut owner = None;
    let all = region.into_iter().flat_map(Element::elements_mut).filter(|child| child.local == "series");
    for (index, series) in all.enumerate() {
        let is_shown = if is_line(series) {
            let own = series.attr("ownerIdx").and_then(|own| own.parse().ok());
            wanted.is_none() || own.is_none() || own == owner
        } else {
            number += 1;
            let is_shown = wanted.is_none_or(|wanted| wanted + 1 == number);
            owner = if is_shown { Some(index) } else { owner };
            is_shown
        };
        // The attribute stays where it is, so that a chart without a change is the same again.
        if is_on(series, "hidden") == is_shown {
            series.set_attr(Ns::NONE, "hidden", if is_shown { "0" } else { "1" });
        }
    }
}

/// Changes a chart with all its series, also those that its kind does not show. Another kind shows
/// them again, and other data is for all of them.
pub fn with_all_series<T>(space: &mut Element, change: impl FnOnce(&mut Element) -> T) -> T {
    let before = shown(space);
    if before.is_some() {
        show(space, None);
    }
    let result = change(space);
    if shown(space).is_some() {
        show(space, before.or(Some(0)));
    }
    result
}
