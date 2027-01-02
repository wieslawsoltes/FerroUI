//! What a file says about itself: its title, its author and so on; and how its show runs.

use super::file::BinaryFile;
use super::look::color;
use super::record::{kind, u16_at, u32_at, wide_string};
use super::source::Source;
use crate::model::{CustomShow, Presentation};
use crate::show::{ShowKind, ShowSettings, ShowSlides};
use ferroui_openxml::properties::{CoreProperties, ExtendedProperties};
use ferroui_openxml::Package;

const SUMMARY: &str = "\u{5}SummaryInformation";
const DOCUMENT_SUMMARY: &str = "\u{5}DocumentSummaryInformation";

pub(super) fn write(file: &BinaryFile<'_>, package: &mut Package) {
    let (summary, document) = (file.properties(SUMMARY), file.properties(DOCUMENT_SUMMARY));
    let text = |id| summary.text(id).map(str::to_owned);
    CoreProperties {
        title: text(2),
        subject: text(3),
        creator: text(4),
        keywords: text(5),
        description: text(6),
        last_modified_by: text(8),
        revision: text(9),
        last_printed: summary.time(11),
        created: summary.time(12),
        modified: summary.time(13),
        category: document.text(2).map(str::to_owned),
        ..CoreProperties::default()
    }
    .write(package);
    let mut extended = ExtendedProperties::default();
    for (id, name) in [(14, "Manager"), (15, "Company")] {
        if let Some(value) = document.text(id) {
            extended.set(name, value);
        }
    }
    extended.write(package);
}

/// The shows with a choice of the slides, and how a show runs.
pub(super) fn show(presentation: &mut Presentation, source: &Source<'_>) {
    let shows = source.shows.iter().enumerate().map(|(index, (name, slides))| {
        let slides = slides.iter().filter_map(|id| source.slide(*id));
        CustomShow {
            name: name.clone(),
            id: index as u32,
            slides: slides.map(|index| source.slides[index].uri.as_str().into()).collect(),
        }
    });
    let shows: Vec<CustomShow> = shows.collect();
    if !shows.is_empty() {
        presentation.set_custom_shows(&shows);
    }
    let Some(atom) = source.document.child(kind::SHOW_DOCUMENT_INFO).map(|atom| atom.data) else { return };
    let flags = u16_at(atom, 76);
    let has = |bit: u32| flags >> bit & 1 != 0;
    let (start, end) = (u16_at(atom, 8).into(), u16_at(atom, 10).into());
    let name = wide_string(atom.get(12..76).unwrap_or_default());
    let named = shows.iter().find(|show| has(3) && show.name == name);
    let nothing = super::art::Properties::default();
    let chain = super::art::Chain { own: &nothing, master: None };
    let settings = ShowSettings {
        kind: if has(5) {
            ShowKind::Kiosk
        } else if has(4) {
            ShowKind::Browsed
        } else {
            ShowKind::Presented
        },
        slides: match named {
            _ if has(2) && (1..=end).contains(&start) => ShowSlides::Range(start, end),
            Some(show) => ShowSlides::Custom(show.id),
            None => ShowSlides::All,
        },
        is_looped: has(7),
        has_narration: !has(6),
        has_animation: !has(1),
        uses_timings: has(0),
        pen: Some(color(u32_at(atom, 0), chain)),
        ..ShowSettings::default()
    };
    presentation.set_show_properties(Some(settings.write()));
}
