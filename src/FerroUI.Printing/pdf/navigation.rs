//! What a reader of a PDF document can follow: links on its pages, and the outline beside them.

use super::structure::{PdfStructure, Structure};
use super::{num, text_string, Objects, POINTS_PER_DIP};
use ferroui_base::Rect;
use std::fmt::Write as _;

/// A place in a PDF document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPlace {
    /// The index of the page among those that were written.
    pub page: usize,
    /// How far from the top of the page, in device-independent pixels.
    pub top: f64,
}

/// Where a link of a PDF document leads.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfTarget {
    /// An address outside the document.
    Uri(String),
    /// A place in the document.
    Place(PdfPlace),
}

/// An area of a page that can be clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfLink {
    /// The index of the page among those that were written.
    pub page: usize,
    /// The area in device-independent pixels from the top left corner of the page.
    pub area: Rect,
    pub target: PdfTarget,
    /// What the link is for, which readers show or read aloud.
    pub description: Option<String>,
}

/// An entry of the outline of a PDF document.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfBookmark {
    pub title: String,
    /// 1 for the highest level. An entry is under the one before it with a lower number.
    pub level: u8,
    pub place: PdfPlace,
}

/// The links, the outline and the structure of a PDF document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfNavigation {
    pub links: Vec<PdfLink>,
    pub bookmarks: Vec<PdfBookmark>,
    /// What the parts of the document are, for programs that read it aloud or take its text.
    pub structure: Option<PdfStructure>,
}

/// A page that is written at the end, when its links are known.
pub(super) struct Page {
    pub id: u32,
    pub contents: u32,
    /// The size in points.
    pub width: f64,
    pub height: f64,
}

/// An address as PDF has it: in ASCII, with everything else as the bytes of UTF-8.
fn uri(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    for byte in address.bytes() {
        match byte {
            b'!'..=b'~' => out.push(byte as char),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// A place as the destination of a link or of an entry, `None` for a page that was not written.
fn destination(pages: &[Page], place: PdfPlace) -> Option<String> {
    let page = pages.get(place.page)?;
    let top = (page.height - place.top.max(0.0) * POINTS_PER_DIP).clamp(0.0, page.height);
    Some(format!("/Dest [{} 0 R /XYZ null {} null]", page.id, num(top)))
}

impl PdfNavigation {
    /// Writes the links of a page and returns the entry for them, which is empty without one. In a tagged document the
    /// links know their parts. `written` gets the object and the page of each link.
    pub(super) fn write_links(
        &self,
        objects: &mut Objects,
        pages: &[Page],
        index: usize,
        structure: Option<&Structure>,
        written: &mut [Option<(u32, usize)>],
    ) -> String {
        let page = &pages[index];
        let mut ids = Vec::new();
        for (number, link) in self.links.iter().enumerate().filter(|(_, link)| link.page == index) {
            let target = match &link.target {
                PdfTarget::Uri(address) => format!("/A << /S /URI /URI {} >>", text_string(&uri(address))),
                PdfTarget::Place(place) => match destination(pages, *place) {
                    Some(destination) => destination,
                    None => continue,
                },
            };
            let area = link.area;
            let mut entries = format!(
                "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] /F 4 {target}",
                num(area.x * POINTS_PER_DIP),
                num(page.height - (area.y + area.height) * POINTS_PER_DIP),
                num((area.x + area.width) * POINTS_PER_DIP),
                num(page.height - area.y * POINTS_PER_DIP),
            );
            if let Some(description) = &link.description {
                let _ = write!(entries, " /Contents {}", text_string(description));
            }
            let id = objects.reserve();
            written[number] = Some((id, index));
            if structure.is_some_and(|structure| structure.has_link(number)) {
                // The numbers of the links come after those of the pages.
                let _ = write!(entries, " /StructParent {}", pages.len() + number);
            }
            entries.push_str(" >>");
            objects.write(id, &entries);
            ids.push(format!("{id} 0 R"));
        }
        match ids.is_empty() {
            true => String::new(),
            false => format!(" /Annots [{}]", ids.join(" ")),
        }
    }

    /// Writes the outline and returns the entry of the catalog for it, which is empty without one.
    /// The entries below the highest ones are folded.
    pub(super) fn write_outline(&self, objects: &mut Objects, pages: &[Page]) -> String {
        let entries: Vec<(&PdfBookmark, String)> = self
            .bookmarks
            .iter()
            .filter_map(|bookmark| Some((bookmark, destination(pages, bookmark.place)?)))
            .collect();
        if entries.is_empty() {
            return String::new();
        }
        let root = objects.reserve();
        let ids: Vec<u32> = entries.iter().map(|_| objects.reserve()).collect();
        // The entries that are under each one, and the highest ones.
        let mut under: Vec<Vec<usize>> = vec![Vec::new(); entries.len()];
        let mut top = Vec::new();
        let mut above: Vec<usize> = Vec::new();
        for (index, (bookmark, _)) in entries.iter().enumerate() {
            while above.last().is_some_and(|last| entries[*last].0.level >= bookmark.level) {
                above.pop();
            }
            match above.last() {
                Some(parent) => under[*parent].push(index),
                None => top.push(index),
            }
            above.push(index);
        }
        let ends = |children: &[usize]| match (children.first(), children.last()) {
            (Some(first), Some(last)) => format!(" /First {} 0 R /Last {} 0 R", ids[*first], ids[*last]),
            _ => String::new(),
        };
        objects.write(root, &format!("<< /Type /Outlines{} /Count {} >>", ends(&top), top.len()));
        let mut levels = vec![(root, top)];
        while let Some((parent, children)) = levels.pop() {
            for (at, index) in children.iter().enumerate() {
                let (bookmark, destination) = &entries[*index];
                let mut entry = format!("<< /Title {} /Parent {parent} 0 R {destination}", text_string(&bookmark.title));
                if let Some(before) = at.checked_sub(1) {
                    let _ = write!(entry, " /Prev {} 0 R", ids[children[before]]);
                }
                if let Some(next) = children.get(at + 1) {
                    let _ = write!(entry, " /Next {} 0 R", ids[*next]);
                }
                let own = std::mem::take(&mut under[*index]);
                if !own.is_empty() {
                    let _ = write!(entry, "{} /Count -{}", ends(&own), own.len());
                }
                entry.push_str(" >>");
                objects.write(ids[*index], &entry);
                levels.push((ids[*index], own));
            }
        }
        format!(" /Outlines {root} 0 R")
    }
}
