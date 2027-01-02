//! Taking content over from another document, with everything it refers to.

use crate::content::*;
use crate::props::*;
use crate::resources::Resource;
use crate::{AbstractList, Comment, Document, Level, LevelOverride, Note, Str, Style, StyleKind};
use ferroui_openxml::{rel, Element, Ns};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Copies content of one document so that it fits into another one.
pub(crate) struct Importer<'d> {
    source: &'d Document,
    pub target: &'d mut Document,
    /// Both are the same document: styles, lists and resources are there already.
    same: bool,
    /// The numbers of lists begin anew.
    restarts: bool,
    resources: FxHashMap<u32, Option<u32>>,
    parts: FxHashMap<String, String>,
    styles: FxHashMap<Str, Option<Str>>,
    lists: FxHashMap<i32, i32>,
    stories: FxHashMap<StoryId, StoryId>,
    comments: FxHashMap<u32, u32>,
    points: FxHashMap<u32, u32>,
    next_point: u32,
    names: Vec<Str>,
    wraps: FxHashMap<usize, (Arc<Wrap>, Arc<Wrap>)>,
    runs: FxHashMap<usize, (Arc<RunProps>, Arc<RunProps>)>,
}

impl<'d> Importer<'d> {
    pub fn new(source: &'d Document, target: &'d mut Document, same: bool) -> Self {
        let (next_point, names) = (1, Vec::new());
        let mut importer = Self::go_on(source, target, next_point, names);
        importer.same = same;
        importer.find_points();
        importer
    }

    /// Goes on with one more document that is the same but for its text. The names of bookmarks
    /// are those the last one ended with.
    pub fn go_on(
        source: &'d Document,
        target: &'d mut Document,
        next_point: u32,
        names: Vec<Str>,
    ) -> Self {
        Self {
            source,
            target,
            same: true,
            restarts: false,
            resources: FxHashMap::default(),
            parts: FxHashMap::default(),
            styles: FxHashMap::default(),
            lists: FxHashMap::default(),
            stories: FxHashMap::default(),
            comments: FxHashMap::default(),
            points: FxHashMap::default(),
            next_point,
            names,
            wraps: FxHashMap::default(),
            runs: FxHashMap::default(),
        }
    }

    /// The number of the next point, and the names that are taken.
    pub fn end(self) -> (u32, Vec<Str>) {
        (self.next_point, self.names)
    }

    /// Lets a story of the target stand for the one of the source with the same number.
    pub fn keep_story(&mut self, id: StoryId) {
        self.stories.insert(id, id);
    }

    /// Lets the next copy of something have stories of its own.
    pub fn forget_stories(&mut self) {
        self.stories.clear();
    }

    /// Lets the numbers of lists in the text begin anew.
    pub fn restart_lists(&mut self) {
        self.restarts = true;
    }

    fn find_points(&mut self) {
        let (next_point, names) = (&mut self.next_point, &mut self.names);
        let target = &*self.target;
        for (_, story) in target.stories() {
            story.visit_paragraphs(&mut |paragraph| {
                for point in &paragraph.points {
                    match &point.kind {
                        PointKind::BookmarkStart { id, name, .. } => {
                            *next_point = (*next_point).max(id.saturating_add(1));
                            names.push(name.clone());
                        }
                        PointKind::MoveStart { id, .. } => {
                            *next_point = (*next_point).max(id.saturating_add(1));
                        }
                        _ => {}
                    }
                }
            });
        }
    }

    /// Styles and lists that are the same in both documents, as in two versions of one, stay the
    /// same.
    pub fn know_same_names(&mut self) {
        let (source, target) = (self.source, &*self.target);
        for style in source.styles.iter() {
            let other = target.styles.get(&style.id);
            if other.is_some_and(|other| (other.kind, &other.name) == (style.kind, &style.name)) {
                self.styles.insert(style.id.clone(), Some(style.id.clone()));
            }
        }
        for list in source.numbering.lists() {
            let Some(other) = target.numbering.list(list.id) else {
                continue;
            };
            let one = source.numbering.definition_of(list, &source.styles);
            let two = target.numbering.definition_of(other, &target.styles);
            let same = match (one, two) {
                (Some(one), Some(two)) => one.levels == two.levels,
                _ => false,
            };
            if same && list.overrides == other.overrides {
                self.lists.insert(list.id, list.id);
            }
        }
    }

    /// A number for a point that is not in use.
    pub fn new_point(&mut self) -> u32 {
        self.next_point += 1;
        self.next_point - 1
    }

    pub fn blocks(&mut self, blocks: &[Arc<Block>]) -> Vec<Arc<Block>> {
        blocks.iter().map(|block| self.block(block)).collect()
    }

    fn block(&mut self, block: &Arc<Block>) -> Arc<Block> {
        Arc::new(match &**block {
            Block::Paragraph(paragraph) => Block::Paragraph(self.paragraph(paragraph)),
            Block::Table(table) => Block::Table(Table {
                props: self.table_props(&table.props),
                grid: table.grid.clone(),
                rows: table.rows.iter().map(|row| self.row(row)).collect(),
                wrap: self.wrap(table.wrap.as_ref()),
            }),
            Block::Other(other) => Block::Other(Other {
                element: self.element(&other.element),
                wrap: self.wrap(other.wrap.as_ref()),
            }),
        })
    }

    fn row(&mut self, row: &Row) -> Arc<Row> {
        let mut props = row.props.clone();
        if let Some(exceptions) = &row.props.exceptions {
            let exceptions = self.table_props(exceptions);
            Arc::make_mut(&mut props).exceptions = Some(exceptions);
        }
        let cells = row.cells.iter().map(|cell| {
            Arc::new(Cell {
                props: cell.props.clone(),
                blocks: self.blocks(&cell.blocks),
                wrap: self.wrap(cell.wrap.as_ref()),
            })
        });
        Arc::new(Row {
            props,
            cells: cells.collect(),
            wrap: None,
            id: None,
        })
    }

    pub fn table_props(&mut self, props: &Arc<TableProps>) -> Arc<TableProps> {
        let Some(style) = &props.style else {
            return props.clone();
        };
        let new = self.style(style);
        if new.as_ref() == Some(style) {
            return props.clone();
        }
        Arc::new(TableProps {
            style: new,
            ..(**props).clone()
        })
    }

    fn paragraph(&mut self, paragraph: &Paragraph) -> Paragraph {
        let mut copy = Paragraph {
            props: self.paragraph_props(&paragraph.props),
            mark: self.run_props(&paragraph.mark),
            mark_revisions: paragraph.mark_revisions.clone(),
            section: paragraph
                .section
                .as_ref()
                .map(|section| self.section(section)),
            text: paragraph.text.clone(),
            runs: Vec::with_capacity(paragraph.runs.len()),
            points: Vec::new(),
            wrap: self.wrap(paragraph.wrap.as_ref()),
            id: None,
            folded: paragraph.folded,
        };
        for run in &paragraph.runs {
            let content = match &run.content {
                Content::Object(object) => Content::Object(self.object(object)),
                other => other.clone(),
            };
            copy.runs.push(Run {
                length: run.length,
                props: self.run_props(&run.props),
                content,
                wrap: self.wrap(run.wrap.as_ref()),
            });
        }
        for point in &paragraph.points {
            if let Some(kind) = self.point(&point.kind) {
                copy.points.push(Point {
                    offset: point.offset,
                    kind,
                });
            }
        }
        copy
    }

    /// A range of text keeps its name only when nothing here has it.
    pub fn point(&mut self, kind: &PointKind) -> Option<PointKind> {
        let mut number = |id: u32| {
            *self.points.entry(id).or_insert_with(|| {
                self.next_point += 1;
                self.next_point - 1
            })
        };
        Some(match kind {
            PointKind::BookmarkStart { id, name, columns } => {
                if self.names.contains(name) {
                    return None;
                }
                let id = number(*id);
                self.names.push(name.clone());
                PointKind::BookmarkStart {
                    id,
                    name: name.clone(),
                    columns: *columns,
                }
            }
            PointKind::BookmarkEnd { id } => PointKind::BookmarkEnd {
                id: *self.points.get(id)?,
            },
            PointKind::CommentStart { id } => PointKind::CommentStart {
                id: self.comment(*id)?,
            },
            PointKind::CommentEnd { id } => PointKind::CommentEnd {
                id: self.comment(*id)?,
            },
            PointKind::MoveStart {
                from,
                id,
                name,
                author,
            } => PointKind::MoveStart {
                from: *from,
                id: number(*id),
                name: name.clone(),
                author: author.clone(),
            },
            PointKind::MoveEnd { from, id } => PointKind::MoveEnd {
                from: *from,
                id: number(*id),
            },
            PointKind::PermissionStart { .. } | PointKind::PermissionEnd { .. } => return None,
            PointKind::Other(element) => PointKind::Other(self.element(element)),
        })
    }

    pub fn object(&mut self, object: &Arc<Object>) -> Arc<Object> {
        Arc::new(match &**object {
            Object::Drawing(drawing) => {
                let stories: Vec<StoryId> = drawing
                    .stories
                    .iter()
                    .map(|story| self.story(*story))
                    .collect();
                Object::Drawing(Drawing {
                    element: self.element(&drawing.element),
                    stories,
                    ..drawing.clone()
                })
            }
            Object::Equation(equation) => Object::Equation(Equation {
                element: self.element(&equation.element),
            }),
            Object::Note {
                endnote,
                story,
                custom_mark,
            } => {
                let new = self.story(*story);
                let source = self.source.notes(*endnote);
                let known = source.iter().find(|note| note.story == *story).cloned();
                let notes = if *endnote {
                    &mut self.target.endnotes
                } else {
                    &mut self.target.footnotes
                };
                let notes = Arc::make_mut(notes);
                let id = notes
                    .iter()
                    .map(|note| note.id + 1)
                    .max()
                    .unwrap_or(1)
                    .max(1);
                notes.push(Note {
                    id,
                    separator: known.and_then(|note| note.separator),
                    story: new,
                });
                Object::Note {
                    endnote: *endnote,
                    story: new,
                    custom_mark: *custom_mark,
                }
            }
            Object::Comment { id } => match self.comment(*id) {
                Some(id) => Object::Comment { id },
                None => Object::Other(Arc::new(Element::new(Ns::W, "commentReference"))),
            },
            Object::Ruby(ruby) => {
                let mut ruby = ruby.clone();
                for (_, props) in ruby.base.iter_mut().chain(&mut ruby.text) {
                    *props = self.run_props(props);
                }
                Object::Ruby(ruby)
            }
            Object::Other(element) => Object::Other(self.element(element)),
            _ => return object.clone(),
        })
    }

    /// Copies a story. One that refers to itself does not run on.
    fn story(&mut self, id: StoryId) -> StoryId {
        if let Some(known) = self.stories.get(&id) {
            return *known;
        }
        let Some(story) = self.source.story(id).cloned() else {
            return id;
        };
        let new = self.target.add_story(Story::empty(story.kind));
        self.stories.insert(id, new);
        let blocks = self.blocks(&story.blocks);
        self.target.set_story(
            new,
            Arc::new(Story {
                kind: story.kind,
                blocks,
            }),
        );
        new
    }

    pub fn comment(&mut self, id: u32) -> Option<u32> {
        if let Some(known) = self.comments.get(&id) {
            return Some(*known);
        }
        let comment = self.source.comment(id)?.clone();
        let new = self
            .target
            .comments
            .iter()
            .map(|comment| comment.id + 1)
            .max()
            .unwrap_or(0);
        self.comments.insert(id, new);
        let story = self.story(comment.story);
        let parent = comment.parent.and_then(|parent| self.comment(parent));
        Arc::make_mut(&mut self.target.comments).push(Comment {
            id: new,
            story,
            parent,
            durable_id: None,
            ..comment
        });
        Some(new)
    }

    pub fn section(&mut self, section: &Arc<SectionProps>) -> Arc<SectionProps> {
        let mut copy = (**section).clone();
        for header in copy.headers.iter_mut().flatten() {
            header.story = self.story(header.story);
        }
        Arc::new(copy)
    }

    pub fn wrap(&mut self, wrap: Option<&Arc<Wrap>>) -> Option<Arc<Wrap>> {
        let wrap = wrap?;
        let key = Arc::as_ptr(wrap) as usize;
        if let Some((_, new)) = self.wraps.get(&key) {
            return Some(new.clone());
        }
        let kind = match &wrap.kind {
            WrapKind::Element(element) => WrapKind::Element(self.element(element)),
            WrapKind::Control(control) => {
                let mut control = control.clone();
                control.id = None;
                control.props = control.props.as_ref().map(|props| self.run_props(props));
                WrapKind::Control(control)
            }
            kind => kind.clone(),
        };
        let new = Wrap::new(self.wrap(wrap.parent.as_ref()), kind);
        self.wraps.insert(key, (wrap.clone(), new.clone()));
        Some(new)
    }

    // ----- Styles and lists -----

    pub fn run_props(&mut self, props: &Arc<RunProps>) -> Arc<RunProps> {
        if self.same || props.style.is_none() {
            return props.clone();
        }
        let key = Arc::as_ptr(props) as usize;
        if let Some((_, new)) = self.runs.get(&key) {
            return new.clone();
        }
        let style = props.style.as_ref().and_then(|style| self.style(style));
        let new = if style == props.style {
            props.clone()
        } else {
            Arc::new(RunProps {
                style,
                ..(**props).clone()
            })
        };
        self.runs.insert(key, (props.clone(), new.clone()));
        new
    }

    pub fn paragraph_props(&mut self, props: &Arc<ParagraphProps>) -> Arc<ParagraphProps> {
        if self.same {
            let number = props.list.and_then(|list| list.list);
            let new = number.and_then(|number| self.restarted(number));
            let (Some(list), Some(_)) = (props.list, new) else {
                return props.clone();
            };
            return Arc::new(ParagraphProps {
                list: Some(ListRef { list: new, ..list }),
                ..(**props).clone()
            });
        }
        if props.style.is_none() && props.list.is_none() {
            return props.clone();
        }
        let style = props.style.as_ref().and_then(|style| self.style(style));
        let list = props.list.map(|list| ListRef {
            list: list.list.map(|number| self.list(number)),
            level: list.level,
        });
        if style == props.style && list == props.list {
            return props.clone();
        }
        Arc::new(ParagraphProps {
            style,
            list,
            ..(**props).clone()
        })
    }

    /// The style here that stands for one of the source: the one of the same name, or a copy.
    pub fn style(&mut self, id: &Str) -> Option<Str> {
        if self.same {
            return Some(id.clone());
        }
        if let Some(known) = self.styles.get(id) {
            return known.clone();
        }
        let style = self.source.styles.get(id)?.clone();
        let known = self
            .target
            .styles
            .by_name(&style.name)
            .filter(|known| known.kind == style.kind)
            .map(|known| (known.id.clone(), known.default));
        if let Some((known, is_default)) = known {
            let known = (!is_default || style.kind == StyleKind::Table).then_some(known);
            self.styles.insert(id.clone(), known.clone());
            return known;
        }
        let new = if self.target.styles.get(id).is_some() {
            self.target.styles.free_id(id)
        } else {
            id.clone()
        };
        self.styles.insert(id.clone(), Some(new.clone()));
        let mut copy: Style = (*style).clone();
        copy.id = new.clone();
        copy.default = false;
        // It is there before those it names are copied, which can name it too.
        Arc::make_mut(&mut self.target.styles).set(copy.clone());
        copy.based_on = self.linked(&style.based_on, style.kind);
        copy.next = self.linked(&style.next, StyleKind::Paragraph);
        copy.link = match style.kind {
            StyleKind::Paragraph => self.linked(&style.link, StyleKind::Character),
            _ => self.linked(&style.link, StyleKind::Paragraph),
        };
        copy.props.paragraph = self.style_lists(&style.props.paragraph);
        Arc::make_mut(&mut self.target.styles).set(copy);
        Some(new)
    }

    /// A style that another one names; for the one of plain text that is the one here.
    fn linked(&mut self, id: &Option<Str>, kind: StyleKind) -> Option<Str> {
        let id = id.as_ref()?;
        self.style(id).or_else(|| {
            self.target
                .styles
                .default_style(kind)
                .map(|style| style.id.clone())
        })
    }

    fn style_lists(&mut self, props: &Arc<ParagraphProps>) -> Arc<ParagraphProps> {
        let Some(list) = props
            .list
            .filter(|list| list.list.is_some_and(|id| id != 0))
        else {
            return props.clone();
        };
        Arc::new(ParagraphProps {
            list: Some(ListRef {
                list: list.list.map(|number| self.list(number)),
                level: list.level,
            }),
            ..(**props).clone()
        })
    }

    /// The list with the same looks whose numbers begin anew, when lists do and this one has
    /// numbers.
    fn restarted(&mut self, number: i32) -> Option<i32> {
        if !self.restarts || number == 0 {
            return None;
        }
        if let Some(known) = self.lists.get(&number) {
            return (*known != number).then_some(*known);
        }
        let list = self.target.numbering.list(number)?.clone();
        let styles = self.target.styles.clone();
        let definition = self.target.numbering.definition_of(&list, &styles)?;
        let has_numbers =
            |level: &Level| !matches!(level.format, NumberFormat::Bullet | NumberFormat::None);
        if !definition.levels.iter().any(has_numbers) {
            self.lists.insert(number, number);
            return None;
        }
        let starts: Vec<(u8, i32)> = definition
            .levels
            .iter()
            .map(|level| (level.level, level.start))
            .collect();
        let numbering = Arc::make_mut(&mut self.target.numbering);
        let mut copy = (*list).clone();
        copy.id = numbering.add_list(list.definition);
        for (level, start) in starts {
            let known = copy.overrides.iter_mut().find(|own| own.level == level);
            match known {
                Some(known) => {
                    known.start.get_or_insert(start);
                }
                None => copy.overrides.push(LevelOverride {
                    level,
                    start: Some(start),
                    definition: None,
                }),
            }
        }
        copy.overrides.sort_by_key(|own| own.level);
        let new = copy.id;
        numbering.set_list(copy);
        self.lists.insert(number, new);
        Some(new)
    }

    /// The list here for one of the source: a copy, of a definition that is shared with others
    /// that look the same.
    fn list(&mut self, number: i32) -> i32 {
        if number == 0 {
            return 0;
        }
        if let Some(known) = self.lists.get(&number) {
            return *known;
        }
        let Some(list) = self.source.numbering.list(number).cloned() else {
            return 0;
        };
        let Some(definition) = self
            .source
            .numbering
            .definition_of(&list, &self.source.styles)
            .cloned()
        else {
            return 0;
        };
        let same = |known: &AbstractList| {
            known.levels == definition.levels
                || (known.number_id.is_some() && known.number_id == definition.number_id)
        };
        let known = self
            .target
            .numbering
            .definitions()
            .find(|known| same(known))
            .map(|known| known.id);
        let numbering = Arc::make_mut(&mut self.target.numbering);
        let new = match known {
            Some(definition) => numbering.add_list(definition),
            None => {
                let mut copy = (*definition).clone();
                copy.style_link = None;
                copy.number_style_link = None;
                for level in &mut copy.levels {
                    level.picture = None;
                }
                numbering.add(copy)
            }
        };
        self.lists.insert(number, new);
        if !list.overrides.is_empty() {
            if let Some(added) = numbering.list(new) {
                let mut added = (**added).clone();
                added.overrides = list.overrides.clone();
                numbering.set_list(added);
            }
        }
        // The styles of its levels.
        let linked: Vec<(usize, Str)> = definition
            .levels
            .iter()
            .enumerate()
            .filter_map(|(index, level)| Some((index, level.style.clone()?)))
            .collect();
        if known.is_none() && !linked.is_empty() {
            let styles: Vec<(usize, Option<Str>)> = linked
                .into_iter()
                .map(|(index, style)| (index, self.style(&style)))
                .collect();
            let numbering = Arc::make_mut(&mut self.target.numbering);
            let definition = numbering
                .list(new)
                .and_then(|list| numbering.definition(list.definition))
                .map(|definition| (**definition).clone());
            if let Some(mut definition) = definition {
                for (index, style) in styles {
                    definition.levels[index].style = style;
                }
                numbering.set_definition(definition);
            }
        }
        new
    }

    // ----- Elements and resources -----

    /// An element with the numbers of the resources and stories here.
    fn element(&mut self, element: &Arc<Element>) -> Arc<Element> {
        let refers = |attribute: &ferroui_openxml::xml::Attribute| {
            attribute.ns == Ns::R || (attribute.ns == Ns::O && &*attribute.local == "relid")
        };
        // Each chart has a part of its own, also the copy of one in the same document.
        let is_chart = |element: &Element| element.is(Ns::C, "chart");
        let mut needs = false;
        element.visit(&mut |element| {
            needs = needs
                || element_story(element).is_some()
                || is_chart(element)
                || (!self.same && element.attributes.iter().any(&refers));
        });
        if !needs {
            return element.clone();
        }
        let mut copy = (**element).clone();
        copy.visit_mut(&mut |element| {
            if let Some(story) = element_story(element) {
                *element = story_element(self.story(story));
                return;
            }
            if self.same && !is_chart(element) {
                return;
            }
            for index in 0..element.attributes.len() {
                if !refers(&element.attributes[index]) {
                    continue;
                }
                let Ok(number) = element.attributes[index].value.parse::<u32>() else {
                    continue;
                };
                if let Some(new) = self.resource(number) {
                    element.attributes[index].value = new.to_string().into();
                }
            }
        });
        Arc::new(copy)
    }

    fn resource(&mut self, index: u32) -> Option<u32> {
        if let Some(known) = self.resources.get(&index) {
            return *known;
        }
        let resource = self.source.resources.get(index)?.clone();
        let new = if resource.external {
            Some(self.target.add_resource(resource))
        } else {
            self.resource_part(&resource)
        };
        self.resources.insert(index, new);
        new
    }

    fn resource_part(&mut self, resource: &Resource) -> Option<u32> {
        let source = self.source;
        let part = source.package().part(&resource.target)?;
        let data = part.data().ok()?;
        let is_chart = *resource.relationship == *rel::CHART;
        if source.package().rels(&resource.target).is_empty() && !is_chart {
            // A picture that is here already is used again.
            let (stem, extension) = stem_of(&resource.target);
            let content_type = part.content_type().to_owned();
            return Some(self.target.add_part(
                &resource.relationship,
                stem,
                extension,
                &content_type,
                data,
            ));
        }
        let target = self.part(&resource.target)?;
        Some(self.target.add_resource(Resource {
            relationship: resource.relationship.clone(),
            target: target.into(),
            external: false,
        }))
    }

    /// Copies a part with those it refers to, and returns its name.
    fn part(&mut self, uri: &str) -> Option<String> {
        if let Some(known) = self.parts.get(uri) {
            return Some(known.clone());
        }
        let source = self.source;
        let part = source.package().part(uri)?;
        let (stem, extension) = stem_of(uri);
        let package = self.target.package_mut();
        let new = package.free_uri(stem, extension);
        package.add_part(&new, part.content_type(), part.data().ok()?);
        self.parts.insert(uri.to_owned(), new.clone());
        let relationships: Vec<_> = source.package().rels(uri).iter().cloned().collect();
        for mut relationship in relationships {
            if !relationship.external {
                let target = ferroui_openxml::resolve_target(uri, &relationship.target);
                let Some(target) = self.part(&target) else {
                    continue;
                };
                relationship.target = ferroui_openxml::relative_target(&new, &target).into();
            }
            self.target
                .package_mut()
                .rels_mut(&new)
                .insert(relationship);
        }
        Some(new)
    }
}

/// The name of a part without its number, and its extension.
fn stem_of(uri: &str) -> (&str, &str) {
    let (stem, extension) = uri.rsplit_once('.').unwrap_or((uri, "bin"));
    let stem = stem.trim_end_matches(|char: char| char.is_ascii_digit());
    (stem, extension)
}
