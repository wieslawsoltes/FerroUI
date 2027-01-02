//! Bringing shapes, slides and designs from one presentation into another one, or into the same one
//! again.

use super::compare::comparable;
use super::presentation::{Master, SheetEntry};
use super::sheet::{Sheet, SheetKind};
use super::{Presentation, Shape, ShapeContent, SheetContext, SheetRef};
use crate::timing::Timing;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Styled;
use ferroui_drawingml::text::{ListStyle, TextBody};
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{rel, resolve_target, Element, Ns, Relationships, SmallStr};
use ferroui_openxml_diagram::model::DataModel;
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;
use std::sync::Arc;

/// What something looks like that comes from another presentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteLook {
    /// As the other shapes here: with the colors and the fonts of this theme.
    #[default]
    Destination,
    /// As it was.
    Source,
}

/// A master or a layout as it can be compared with one of another presentation.
fn design_of(document: &Presentation, entry: &SheetEntry) -> Element {
    let sheet = entry.get(&document.package);
    let mut element = sheet.write();
    element.children.retain(|child| !matches!(child, Node::Element(list) if list.local == "sldLayoutIdLst"));
    comparable(document, &sheet, element)
}

/// Copies parts from one package into another one, each of them once.
pub(super) struct PartCopier<'a> {
    source: &'a Presentation,
    is_same: bool,
    /// Whether the one is another version of the other.
    is_version: bool,
    copied: FxHashMap<String, String>,
    /// The slides of the source that are in the target too, for the links of versions.
    slides: FxHashMap<String, Arc<str>>,
}

impl<'a> PartCopier<'a> {
    pub(super) fn new(source: &'a Presentation, target: &Presentation) -> Self {
        let is_same = source.is_same_document(target);
        Self { source, is_same, is_version: false, copied: FxHashMap::default(), slides: FxHashMap::default() }
    }

    /// The same for two versions of a presentation.
    pub(super) fn of_version(source: &'a Presentation, target: &Presentation) -> Self {
        let slides = target.slides.iter().filter_map(|entry| {
            let theirs = source.slides.get(source.index_of(entry.id)?)?;
            Some((theirs.uri.to_ascii_lowercase(), Arc::clone(&entry.uri)))
        });
        let slides = slides.collect();
        Self { slides, is_version: true, ..Self::new(source, target) }
    }

    /// A part of the source in the target, with everything it leads to.
    fn copy(&mut self, target: &mut Presentation, uri: &str) -> Option<String> {
        let key = uri.to_ascii_lowercase();
        if let Some(known) = self.copied.get(&key) {
            return Some(known.clone());
        }
        let package = Arc::clone(&self.source.package);
        let part = package.part(uri)?;
        let is_media = package.rels(uri).is_empty() && !part.content_type().ends_with("xml");
        if is_media {
            // Pictures and videos never change, so one part is enough for all who show them.
            let extension = uri.rsplit_once('.').map_or("bin", |(_, extension)| extension);
            let copy = match self.is_same && target.package.part(uri).is_some() {
                true => uri.to_owned(),
                false => target.add_media(part.data().ok()?, extension, part.content_type()),
            };
            self.copied.insert(key, copy.clone());
            return Some(copy);
        }
        let (path, extension) = uri.rsplit_once('.').unwrap_or((uri, "xml"));
        let copy = target.package.free_uri(path.trim_end_matches(|digit: char| digit.is_ascii_digit()), extension);
        self.copied.insert(key, copy.clone());
        let data = part.data().ok()?;
        Arc::make_mut(&mut target.package).add_part(&copy, part.content_type(), data);
        let mut relationships = Relationships::default();
        for relationship in package.rels(uri) {
            let mut relationship = relationship.clone();
            if !relationship.external {
                let target_uri = resolve_target(uri, &relationship.target);
                // What belongs to one slide does not come along with a part of it.
                if matches!(&*relationship.rel_type, rel::SLIDE | rel::NOTES_SLIDE | rel::SLIDE_LAYOUT) {
                    continue;
                }
                let Some(copied) = self.copy(target, &target_uri) else { continue };
                relationship.target = ferroui_openxml::relative_target(&copy, &copied).as_str().into();
            }
            relationships.insert(relationship);
        }
        *Arc::make_mut(&mut target.package).rels_mut(&copy) = relationships;
        Some(copy)
    }

    /// The relationship `id` of a sheet of the source as one of a sheet of the target.
    pub(super) fn relate(
        &mut self,
        target: &mut Presentation,
        from: &Sheet,
        to: &mut Sheet,
        id: &str,
    ) -> Option<SmallStr> {
        if id.starts_with('/') {
            let uri = self.copy(target, id)?;
            return Some(to.relate(rel::IMAGE, &uri));
        }
        let relationship = from.relationships.get(id)?.clone();
        if relationship.external {
            return Some(to.relate_external(&relationship.rel_type, &relationship.target));
        }
        let uri = resolve_target(&from.uri, &relationship.target);
        if &*relationship.rel_type == rel::SLIDE {
            if let Some(own) = self.slides.get(&uri.to_ascii_lowercase()) {
                return Some(to.relate(rel::SLIDE, own));
            }
            // A link to a slide needs the slide.
            let is_there = self.is_same && target.index_of_part(&uri).is_some();
            return is_there.then(|| to.relate(rel::SLIDE, &uri));
        }
        let uri = self.copy(target, &uri)?;
        Some(to.relate(&relationship.rel_type, &uri))
    }
}

/// Writes the colors and the fonts of a theme as they are, in place of their names.
fn bake(element: &mut Element, context: &SheetContext, placeholder: Option<ferroui_drawingml::color::Rgba>) {
    element.visit_mut(&mut |element| {
        if element.ns != Ns::A {
            return;
        }
        if element.local == "schemeClr" {
            let Some(color) = DrawingColor::read(element) else { return };
            let is_placeholder = element.attr("val") == Some("phClr");
            if is_placeholder && placeholder.is_none() {
                return;
            }
            let rgba = color.resolve(&context.theme_context().colors(placeholder));
            *element = DrawingColor::from(rgba).write();
        } else if let "latin" | "ea" | "cs" | "sym" | "buFont" | "font" = &*element.local {
            let face = element.attr("typeface").filter(|face| face.starts_with('+')).map(SmallStr::new);
            if let Some(face) = face.and_then(|face| context.theme.fonts.resolve(&face, None).map(SmallStr::new)) {
                element.put("typeface", Some(face));
            }
        }
    });
}

/// Makes what shapes of a sheet lead to by some relationships nothing.
pub(super) fn forget_links(sheet: &mut Sheet, is_gone: &dyn Fn(&str) -> bool) {
    for shape in &mut sheet.shapes {
        let mut has_gone = false;
        let mut element = shape.write();
        element.visit_mut(&mut |element| {
            for attribute in &mut element.attributes {
                if attribute.ns == Ns::R && is_gone(&attribute.value) {
                    attribute.value = SmallStr::default();
                    has_gone = true;
                }
            }
            let is_dead = matches!(&*element.local, "hlinkClick" | "hlinkHover" | "hlinkMouseOver")
                && element.attr("action").is_some_and(|action| action.contains("hlinksldjump"))
                && element.attr_ns(Ns::R, "id") == Some("");
            if is_dead {
                element.put("action", Some("ppaction://noaction"));
            }
        });
        if let Some(changed) = has_gone.then(|| Shape::read(&element)).flatten() {
            *shape = Arc::new(changed);
        }
    }
}

fn baked_fill(fill: &Styled<Fill>, context: &SheetContext) -> Option<Fill> {
    let mut element = fill.value.write();
    bake(&mut element, context, fill.placeholder);
    Fill::read(&element)
}

/// A shape that looks on any slide as it does in its context.
pub(super) fn baked(shape: &Shape, context: &SheetContext) -> Shape {
    let mut shape = shape.clone();
    if let Some(children) = shape.children_mut() {
        children.iter_mut().for_each(|child| *child = Arc::new(baked(child, context)));
    }
    let original = shape.clone();
    if !shape.is_group() {
        let seen = context.appearance(&original, None);
        let properties = shape.properties_mut();
        properties.geometry = context.geometry(&original);
        properties.fill = match &seen.fill {
            Some(fill) => baked_fill(fill, context),
            None => Some(Fill::None),
        };
        if let Some(line) = &seen.line {
            let mut value = line.value.clone();
            if let Some(fill) = value.fill.take() {
                value.fill = baked_fill(&Styled { value: fill, placeholder: line.placeholder }, context);
            }
            properties.line = Some(Arc::new(value));
        }
        if let Some(effects) = &seen.effects {
            let mut element = effects.value.write();
            bake(&mut element, context, effects.placeholder);
            let parent = Element::new(Ns::P, "spPr").with_child(element);
            properties.effects = ferroui_drawingml::effect::Effects::find(&parent).map(Arc::new);
        }
        (properties.scene, properties.shape) = (seen.scene, seen.shape);
        shape.style = None;
    }
    shape.set_transform(context.transform(&original).or(shape.transform()));
    if let Some(text) = original.text.as_ref().filter(|text| !text.is_empty() || original.placeholder.is_some()) {
        let mut text = TextBody::clone(text);
        text.properties = Arc::new(context.body_properties(&original));
        let mut styles = ListStyle::clone(&text.list_style);
        styles.inherit(&context.text_styles(&original));
        text.list_style = Arc::new(styles);
        shape.text = Some(Arc::new(text));
    }
    let mut element = shape.write();
    bake(&mut element, context, None);
    Shape::read(&element).unwrap_or(shape)
}

/// A placeholder as a shape of its own, for a slide whose layout has no place for it. Its colors
/// and fonts are still those of a theme.
pub(super) fn released(shape: &Shape, context: &SheetContext) -> Shape {
    let mut free = shape.clone();
    let properties = free.properties_mut();
    properties.transform = context.transform(shape);
    properties.geometry = context.geometry(shape);
    for base in context.bases(shape).into_iter().flatten() {
        // A style comes before everything that is inherited.
        if free.style.is_some() {
            break;
        }
        free.style.clone_from(&base.style);
        let properties = free.properties_mut();
        properties.fill = properties.fill.take().or_else(|| base.properties.fill.clone());
        properties.line = properties.line.take().or_else(|| base.properties.line.clone());
    }
    if let Some(text) = &shape.text {
        let mut text = TextBody::clone(text);
        text.properties = Arc::new(context.body_properties(shape));
        let mut styles = ListStyle::clone(&text.list_style);
        styles.inherit(&context.text_styles(shape));
        text.list_style = Arc::new(styles);
        free.text = Some(Arc::new(text));
    }
    free.placeholder = None;
    free
}

impl Presentation {
    /// Whether this is another state of the same document: the one was made from the other by
    /// editing, and not by opening a file again.
    pub fn is_same_document(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }

    /// Adds shapes of a sheet of another presentation, or of this one, to a sheet. Their places are
    /// those they have on their sheet; shapes of groups are not for this. Returns the identifiers
    /// of the new shapes.
    pub fn import_shapes(
        &mut self,
        source: &Presentation,
        from: SheetRef,
        shapes: &[Arc<Shape>],
        to: SheetRef,
        look: PasteLook,
    ) -> Vec<u32> {
        self.copy_shapes(PartCopier::new(source, self), from, shapes, to, look)
    }

    /// The same with a copier that knows more about the two.
    pub(super) fn copy_shapes(
        &mut self,
        mut copier: PartCopier<'_>,
        from: SheetRef,
        shapes: &[Arc<Shape>],
        to: SheetRef,
        look: PasteLook,
    ) -> Vec<u32> {
        let source = copier.source;
        let (Some(from), Some(mut sheet)) = (source.sheet(from), self.sheet(to).map(|sheet| Sheet::clone(&sheet)))
        else {
            return Vec::new();
        };
        let context = source.context(&from);
        let layout = self.context(&Arc::new(sheet.clone())).layout;
        let mut map: FxHashMap<u32, u32> = FxHashMap::default();
        let mut added = Vec::new();
        for shape in shapes {
            let mut shape = match look {
                PasteLook::Source if !copier.is_same => baked(shape, &context),
                _ => Shape::clone(shape),
            };
            if let Some(place) = shape.placeholder.clone() {
                let is_taken = |shape: &Arc<Shape>| {
                    shape.placeholder.as_ref().is_some_and(|own| own.index == place.index && own.kind == place.kind)
                };
                let has_place = layout.as_ref().is_some_and(|layout| place.in_layout(&layout.shapes).is_some());
                if sheet.shapes.iter().any(is_taken) || !(has_place || copier.is_version) {
                    shape = match look {
                        PasteLook::Source if !copier.is_same => {
                            shape.placeholder = None;
                            shape
                        }
                        _ => released(&shape, &context),
                    };
                }
            }
            let frames = shape.diagrams();
            let drawings = frames.into_iter().map(|frame| frame.saved_drawing(&source.package, &from)).collect();
            match copier.is_same || copier.is_version {
                true => shape.renew_zooms(),
                // What they lead to is not here.
                false => shape.forget_zooms(),
            }
            if shape.has_relationships() {
                shape.map_relationships(&mut |id| copier.relate(self, &from, &mut sheet, id));
            }
            self.relate_drawings(&mut copier, &shape, drawings, &mut sheet);
            self.take_table_styles(&shape, source);
            let mut next = sheet.free_id();
            match copier.is_version {
                true => {
                    // Each keeps its own, so that one can tell later which belong together.
                    let mut taken = FxHashSet::default();
                    sheet.visit(&mut |shape| {
                        taken.insert(shape.id);
                    });
                    next = next.max(from.free_id());
                    let own = shape.id;
                    let number = &mut |id: u32| {
                        let is_of_another = id != own && from.shapes.iter().any(|shape| shape.id == id);
                        if !is_of_another && taken.insert(id) {
                            return id;
                        }
                        next += 1;
                        next - 1
                    };
                    renumber(&mut shape, number, &mut map);
                }
                false => {
                    let number = &mut |_| {
                        next += 1;
                        next - 1
                    };
                    renumber(&mut shape, number, &mut map);
                }
            }
            added.push(shape.id);
            sheet.shapes.push(Arc::new(shape));
        }
        // What shapes say about each other follows their new numbers.
        for id in &added {
            sheet.change_shape(*id, |shape| map_connections(shape, &map));
        }
        super::diagram::reload(&mut sheet, &self.package);
        if let Some(timing) = &from.timing {
            let mut timing = Timing::read(timing);
            timing.retain_shapes(&|id| map.contains_key(&id));
            if !timing.is_empty() {
                timing.map_shapes(&|id| map.get(&id).copied().unwrap_or(id));
                timing.map_sounds(&mut |id| copier.relate(self, &from, &mut sheet, id).map(|id| id.to_string()));
                let mut own = sheet.timing.as_deref().map(Timing::read).unwrap_or_default();
                own.append(timing);
                sheet.timing = own.write(&sheet).map(Arc::new);
            }
        }
        self.replace_sheet(to, sheet);
        added
    }

    /// Changes the text of links in a text that comes from another sheet.
    pub fn import_text(&mut self, source: &Presentation, from: SheetRef, text: &TextBody, to: SheetRef) -> TextBody {
        let has_links = text
            .paragraphs
            .iter()
            .flat_map(|paragraph| &paragraph.runs)
            .any(|run| run.properties.click.is_some() || run.properties.hover.is_some());
        let mut holder = Shape::text_box(text.clone(), Default::default());
        if let (true, Some(from), Some(sheet)) = (has_links, source.sheet(from), self.sheet(to)) {
            let mut sheet = Sheet::clone(&sheet);
            let mut copier = PartCopier::new(source, self);
            holder.map_relationships(&mut |id| copier.relate(self, &from, &mut sheet, id));
            self.replace_sheet(to, sheet);
        }
        holder.text.map(|text| TextBody::clone(&text)).unwrap_or_default()
    }

    fn replace_sheet(&mut self, at: SheetRef, sheet: Sheet) {
        self.change_sheet(at, |known| *known = sheet);
    }

    /// Copies the saved shapes of the diagrams in a shape. Only the data of a diagram names them, by
    /// a relationship of the sheet.
    fn relate_drawings(
        &mut self,
        copier: &mut PartCopier<'_>,
        shape: &Shape,
        drawings: Vec<Option<String>>,
        sheet: &mut Sheet,
    ) {
        let parts: Vec<_> = shape.diagrams().into_iter().map(|frame| frame.part(sheet, "dm")).collect();
        for (data, drawing) in parts.into_iter().zip(drawings) {
            let (Some(data), Some(drawing)) = (data, drawing) else { continue };
            let Some(copy) = copier.copy(self, &drawing) else { continue };
            let id = sheet.relate(rel::DIAGRAM_PERSIST_LAYOUT, &copy);
            let model =
                self.package.part(&data).and_then(|part| part.element().ok()).map(|part| DataModel::read(&part));
            if let Some(Ok(mut model)) = model {
                model.set_drawing_relationship(Some(&id));
                if let Some(part) = Arc::make_mut(&mut self.package).part_mut(&data) {
                    part.set_data(model.write().to_part());
                }
            }
        }
    }

    /// The styles of the tables in a shape, which every document defines itself.
    fn take_table_styles(&mut self, shape: &Shape, source: &Presentation) {
        for child in shape.children() {
            self.take_table_styles(child, source);
        }
        let ShapeContent::Table(table) = &shape.content else { return };
        let Some(style) = table.properties.style.as_deref() else { return };
        if self.table_styles.styles.iter().any(|known| known.id.eq_ignore_ascii_case(style)) {
            return;
        }
        if let Some(style) = source.table_styles.find(style) {
            Arc::make_mut(&mut self.table_styles).styles.push(style);
            self.are_table_styles_changed = true;
        }
    }

    /// Inserts slides of another presentation, or of this one, in front of the one that is at `at`.
    /// Returns where they are. With the look of their source, they bring their master along.
    pub fn import_slides(
        &mut self,
        source: &Presentation,
        slides: &[usize],
        at: usize,
        look: PasteLook,
    ) -> Range<usize> {
        let at = at.min(self.slides.len());
        let mut copier = PartCopier::new(source, self);
        // The new ones get the layouts of the slide they come behind.
        let neighbor = self.slide(at.saturating_sub(1));
        let master = self.layout_of(&neighbor).map_or(0, |(master, _)| master);
        let mut after = at.checked_sub(1);
        let section = after.or(Some(at)).and_then(|index| self.section_of(index));
        let sizes = (source.slide_size(), self.slide_size());
        let mut count = 0;
        for index in slides {
            let Some(from) = source.slides.get(*index).map(|entry| entry.get(&source.package)) else { continue };
            let mut sheet = Sheet::clone(&from);
            let uri = self.free_uri(SheetKind::Slide);
            (sheet.relationships, sheet.uri) = (Arc::default(), uri.as_str().into());
            let layout = match (copier.is_same, look) {
                (true, _) => from.related(rel::SLIDE_LAYOUT).filter(|uri| self.is_layout(uri)),
                (false, PasteLook::Source) => self.import_layout(&mut copier, &from),
                (false, PasteLook::Destination) => None,
            };
            let is_kept = layout.is_some();
            let layout = layout.or_else(|| {
                let (master, layout) = self.alike_layout(source, &from, master)?;
                Some(self.layout(master, layout)?.uri.to_string())
            });
            for shape in sheet.shapes.iter_mut().filter(|shape| shape.has_zooms()) {
                match copier.is_same {
                    true => Arc::make_mut(shape).renew_zooms(),
                    false => Arc::make_mut(shape).forget_zooms(),
                }
            }
            self.copy_relationships(&mut copier, &from, &mut sheet);
            super::diagram::reload(&mut sheet, &self.package);
            if let Some(layout) = layout {
                sheet.relate(rel::SLIDE_LAYOUT, &layout);
                let based_on = self.entries().find(|entry| entry.uri.eq_ignore_ascii_case(&layout)).cloned();
                if let Some(based_on) = based_on.filter(|_| !is_kept) {
                    super::placeholder::change_layout(&mut sheet, &based_on.get(&self.package), false);
                }
            }
            if sizes.0 != sizes.1 {
                super::scale::scale_sheet(&mut sheet, sizes.0, sizes.1, super::SizeMode::Fit);
            }
            for shape in &from.shapes {
                self.take_table_styles(shape, source);
            }
            let id = self.insert_sheet(at + count, sheet);
            if let Some(section) = section {
                self.put_in_section(id, section, after.and_then(|index| self.slide_id(index)));
            }
            if let Some(notes) = source.notes(*index) {
                self.set_notes(at + count, &notes);
            }
            after = Some(at + count);
            count += 1;
        }
        at..at + count
    }

    fn is_layout(&self, uri: &str) -> bool {
        self.masters.iter().flat_map(|master| &master.layouts).any(|layout| layout.uri.eq_ignore_ascii_case(uri))
    }

    /// Gives a copy of a sheet the relationships of the original, with the same identifiers.
    fn copy_relationships(&mut self, copier: &mut PartCopier<'_>, from: &Sheet, sheet: &mut Sheet) {
        let mut relationships = Relationships::default();
        for relationship in &*from.relationships {
            let mut relationship = relationship.clone();
            if !relationship.external {
                let uri = resolve_target(&from.uri, &relationship.target);
                let target = match &*relationship.rel_type {
                    rel::SLIDE_LAYOUT
                    | rel::SLIDE_MASTER
                    | rel::THEME
                    | rel::NOTES_SLIDE
                    | rel::SLIDE_COMMENTS
                    | rel::POWER_POINT_COMMENT => None,
                    rel::SLIDE => Some(uri).filter(|uri| copier.is_same && self.index_of_part(uri).is_some()),
                    _ => copier.copy(self, &uri),
                };
                let Some(target) = target else { continue };
                relationship.target = ferroui_openxml::relative_target(&sheet.uri, &target).as_str().into();
            }
            relationships.insert(relationship);
        }
        // Links to slides that are not here do nothing.
        let is_gone =
            |id: &str| !id.is_empty() && relationships.get(id).is_none() && from.relationships.get(id).is_some();
        forget_links(sheet, &is_gone);
        sheet.relationships = Arc::new(relationships);
    }

    /// The layout of this presentation that is most like the one of a slide of another one.
    pub(super) fn alike_layout(&self, source: &Presentation, slide: &Sheet, master: usize) -> Option<(usize, usize)> {
        let layouts = &self.masters.get(master)?.layouts;
        let own = source.layout_of(slide).and_then(|(master, layout)| source.layout(master, layout));
        let find =
            |is_alike: &dyn Fn(&Sheet) -> bool| layouts.iter().position(|layout| is_alike(&layout.get(&self.package)));
        let kind = |sheet: &Sheet| sheet.attribute("type").map(SmallStr::new);
        let found = own.and_then(|own| {
            find(&|layout| layout.name == own.name)
                .or_else(|| find(&|layout| kind(layout).is_some() && kind(layout) == kind(&own)))
        });
        let found = found.or_else(|| find(&|layout| layout.attribute("type") == Some("obj")));
        Some((master, found.unwrap_or(1.min(layouts.len().checked_sub(1)?))))
    }

    /// The part of the layout of a slide of the source, after its whole master was copied.
    fn import_layout(&mut self, copier: &mut PartCopier<'_>, slide: &Sheet) -> Option<String> {
        let (master, layout) = copier.source.layout_of(slide)?;
        let master = self.import_design(copier, master)?;
        Some(self.masters[master].layouts.get(layout)?.uri.to_string())
    }

    /// A master of the source with its theme and its layouts. One that is there already is taken.
    fn import_design(&mut self, copier: &mut PartCopier<'_>, index: usize) -> Option<usize> {
        self.master_like(copier.source, index).or_else(|| self.copy_design(copier, index))
    }

    /// The master that is the same as one of another presentation.
    pub(super) fn master_like(&self, source: &Presentation, index: usize) -> Option<usize> {
        let master = source.masters.get(index)?;
        let theme = master.theme(&source.package);
        let is_same = |own: &SheetEntry, theirs: &SheetEntry| {
            Arc::ptr_eq(&own.get(&self.package), &theirs.get(&source.package))
                || design_of(self, own) == design_of(source, theirs)
        };
        self.masters.iter().position(|known| {
            known.layouts.len() == master.layouts.len()
                && known.theme(&self.package).element() == theme.element()
                && is_same(&known.entry, &master.entry)
                && known.layouts.iter().zip(&master.layouts).all(|(own, theirs)| is_same(own, theirs))
        })
    }

    /// Adds a master of the source, also when there is one like it.
    fn copy_design(&mut self, copier: &mut PartCopier<'_>, index: usize) -> Option<usize> {
        let source = copier.source;
        let master = source.masters.get(index)?;
        let from = master.entry.get(&source.package);
        let theme = master.theme(&source.package);
        let uri = self.free_uri(SheetKind::Master);
        let mut sheet = Sheet::clone(&from);
        sheet.uri = uri.as_str().into();
        self.copy_relationships(copier, &from, &mut sheet);
        let theme_uri = self.package.free_uri("/ppt/theme/theme", "xml");
        let package = Arc::make_mut(&mut self.package);
        package.add_part(&theme_uri, ferroui_openxml::ct::THEME, theme.element().to_part());
        // The pictures that the theme fills with.
        let mut relationships = Relationships::default();
        for relationship in source.package.rels(&master.theme_uri) {
            let mut relationship = relationship.clone();
            if !relationship.external {
                let uri = resolve_target(&master.theme_uri, &relationship.target);
                let Some(copy) = copier.copy(self, &uri) else { continue };
                relationship.target = ferroui_openxml::relative_target(&theme_uri, &copy).as_str().into();
            }
            relationships.insert(relationship);
        }
        *Arc::make_mut(&mut self.package).rels_mut(&theme_uri) = relationships;
        sheet.relate(rel::THEME, &theme_uri);
        sheet.set_child("sldLayoutIdLst", None);
        let id = self.free_master_id();
        let at = self.masters.len();
        self.masters.push(Arc::new(Master::new(id, sheet, &theme_uri, theme)));
        for layout in &master.layouts {
            let from = layout.get(&source.package);
            let mut sheet = Sheet::clone(&from);
            sheet.uri = self.free_uri(SheetKind::Layout).as_str().into();
            self.copy_relationships(copier, &from, &mut sheet);
            sheet.relate(rel::SLIDE_MASTER, &uri);
            let id = self.free_master_id();
            Arc::make_mut(&mut self.masters[at]).layouts.push(SheetEntry::changed(id, Arc::new(sheet)));
        }
        if source.slide_size() != self.slide_size() {
            let (from, to) = (source.slide_size(), self.slide_size());
            super::scale::scale_master(Arc::make_mut(&mut self.masters[at]), &self.package, from, to);
        }
        Some(at)
    }

    /// Adds a master of another presentation with its theme and its layouts. Returns its index.
    pub fn add_design(&mut self, source: &Presentation, index: usize) -> Option<usize> {
        let mut copier = PartCopier::new(source, self);
        self.copy_design(&mut copier, index)
    }

    /// Gives slides the design of another presentation: its master, its layouts and its theme. A
    /// master that no slide uses after it goes, unless it is to be preserved.
    pub fn apply_design(&mut self, source: &Presentation, slides: &[usize]) -> bool {
        let mut copier = PartCopier::new(source, self);
        let Some(design) = self.import_design(&mut copier, 0) else { return false };
        for index in slides {
            let slide = self.slide(*index);
            let Some((master, _)) = self.layout_of(&slide) else { continue };
            if master == design {
                continue;
            }
            let this = self.clone();
            if let Some((_, layout)) = self.alike_layout(&this, &slide, design) {
                self.set_layout(*index, design, layout);
            }
        }
        self.remove_unused_masters();
        true
    }

    /// Removes the masters no slide uses, except those that are to be preserved.
    pub fn remove_unused_masters(&mut self) {
        let used: Vec<usize> = self.slides().filter_map(|slide| self.layout_of(&slide)).map(|found| found.0).collect();
        let mut index = 0;
        let package = Arc::clone(&self.package);
        let before = self.masters.len();
        self.masters.retain(|master| {
            let is_preserved = master.entry.get(&package).attribute("preserve").is_some_and(|value| value != "0");
            index += 1;
            used.contains(&(index - 1)) || is_preserved || (used.is_empty() && index == before)
        });
    }
}

impl Presentation {
    /// A copy of a slide for its own document, with the parts that belong to one slide only.
    pub(super) fn copy_of_slide(&mut self, index: usize) -> Option<usize> {
        let source = self.clone();
        let range = self.import_slides(&source, &[index], index + 1, PasteLook::Destination);
        (!range.is_empty()).then_some(range.start)
    }
}

/// Gives a shape and the ones in it other identifiers.
fn renumber(shape: &mut Shape, number: &mut dyn FnMut(u32) -> u32, map: &mut FxHashMap<u32, u32>) {
    let id = number(shape.id);
    map.insert(shape.id, id);
    shape.id = id;
    if let Some(children) = shape.children_mut() {
        children.iter_mut().for_each(|child| renumber(Arc::make_mut(child), number, map));
    }
}

fn map_connections(shape: &mut Shape, map: &FxHashMap<u32, u32>) {
    let connections = shape.connections();
    if connections.iter().any(Option::is_some) {
        shape.set_connections(
            connections.map(|end| end.and_then(|end| Some(super::Connection { shape: *map.get(&end.shape)?, ..end }))),
        );
    }
    if let Some(children) = shape.children_mut() {
        children.iter_mut().for_each(|child| map_connections(Arc::make_mut(child), map));
    }
}
