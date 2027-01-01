//! The styles, the lists and the comments of a file.

use super::props_read::{author, Ends};
use super::read::Context;
use super::write::PartWriter;
use super::W;
use crate::content::*;
use crate::props::*;
use crate::{
    AbstractList, Comment, Level, LevelOverride, LevelSuffix, List, ListKind, Note, Numbering, Str,
    Style, StyleKind, StylePart, Styles,
};
use ferroui_openxml::units::on_off;
use ferroui_openxml::xml::Reader;
use ferroui_openxml::{Ns, Result};
use std::sync::Arc;

fn value(reader: &Reader<'_>) -> Option<Str> {
    reader.attr("val").map(Str::from)
}

fn int<T: std::str::FromStr>(reader: &Reader<'_>, name: &str) -> Option<T> {
    reader.raw_attr(name)?.trim().parse().ok()
}

impl Context<'_> {
    pub fn styles(&mut self, reader: &mut Reader<'_>) -> Result<Styles> {
        let mut styles = Styles::default();
        reader.root()?;
        while let Some(start) = reader.next_child()? {
            match start.local {
                "docDefaults" => {
                    while let Some(start) = reader.next_child()? {
                        let paragraph = start.local == "pPrDefault";
                        while let Some(start) = reader.next_child()? {
                            match start.local {
                                "pPr" if paragraph => {
                                    let props =
                                        self.paragraph_props(reader, &mut Ends::default())?;
                                    styles.paragraph_defaults = Arc::new(props);
                                }
                                "rPr" => styles.run_defaults = Arc::new(self.run_props(reader)?),
                                _ => reader.skip_element()?,
                            }
                        }
                    }
                }
                "latentStyles" => styles.latent = Some(Arc::new(reader.read_element()?)),
                "style" => {
                    let style = self.style(reader)?;
                    styles.set(style);
                }
                _ => reader.skip_element()?,
            }
        }
        Ok(styles)
    }

    fn style(&mut self, reader: &mut Reader<'_>) -> Result<Style> {
        let on = |name: &str| {
            reader
                .raw_attr(name)
                .is_some_and(|value| on_off(Some(value)))
        };
        let kind = reader
            .raw_attr("type")
            .and_then(StyleKind::parse)
            .unwrap_or(StyleKind::Paragraph);
        let id = reader.attr("styleId").unwrap_or_default();
        let mut style = Style::new(kind, id.as_ref(), id.as_ref());
        style.default = on("default");
        style.custom = on("customStyle");
        while let Some(start) = reader.next_child()? {
            let flag = || on_off(reader.raw_attr("val"));
            match start.local {
                "name" => style.name = value(reader).unwrap_or_default(),
                "aliases" => style.aliases = value(reader),
                "basedOn" => style.based_on = value(reader),
                "next" => style.next = value(reader),
                "link" => style.link = value(reader),
                "autoRedefine" => style.auto_redefine = flag(),
                "hidden" => style.hidden = flag(),
                "uiPriority" => style.priority = int(reader, "val"),
                "semiHidden" => style.semi_hidden = flag(),
                "unhideWhenUsed" => style.unhide_when_used = flag(),
                "qFormat" => style.quick = flag(),
                "locked" => style.locked = flag(),
                "rsid" => {}
                "tblStylePr" => {
                    let part = reader.raw_attr("type").and_then(TablePart::parse);
                    let mut props = StylePart::default();
                    while let Some(start) = reader.next_child()? {
                        if !self.style_part(reader, start.local, &mut props)? {
                            reader.skip_element()?;
                        }
                    }
                    style.parts.extend(part.map(|part| (part, props)));
                    continue;
                }
                local => {
                    if !self.style_part(reader, local, &mut style.props)? {
                        style.extra.push(Arc::new(reader.read_element()?));
                    }
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(style)
    }

    fn style_part(
        &mut self,
        reader: &mut Reader<'_>,
        local: &str,
        part: &mut StylePart,
    ) -> Result<bool> {
        match local {
            "pPr" => part.paragraph = Arc::new(self.paragraph_props(reader, &mut Ends::default())?),
            "rPr" => part.run = Arc::new(self.run_props(reader)?),
            "tblPr" => part.table = Arc::new(self.table_props(reader)?),
            "trPr" => part.row = Arc::new(self.row_props(reader)?),
            "tcPr" => part.cell = Arc::new(self.cell_props(reader)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn numbering(&mut self, reader: &mut Reader<'_>) -> Result<Numbering> {
        let mut numbering = Numbering::default();
        reader.root()?;
        while let Some(start) = reader.next_child()? {
            match start.local {
                "numPicBullet" => {
                    let id = int(reader, "numPicBulletId").unwrap_or(0);
                    numbering
                        .pictures
                        .push((id, Arc::new(self.read_element(reader)?)));
                }
                "abstractNum" => {
                    let definition = self.definition(reader)?;
                    numbering.set_definition(definition);
                }
                "num" => {
                    let mut list = List {
                        id: int(reader, "numId").unwrap_or(0),
                        definition: 0,
                        overrides: Vec::new(),
                    };
                    while let Some(start) = reader.next_child()? {
                        match start.local {
                            "abstractNumId" => list.definition = int(reader, "val").unwrap_or(0),
                            "lvlOverride" => {
                                let mut change = LevelOverride {
                                    level: int(reader, "ilvl").unwrap_or(0),
                                    ..LevelOverride::default()
                                };
                                while let Some(start) = reader.next_child()? {
                                    match start.local {
                                        "startOverride" => change.start = int(reader, "val"),
                                        "lvl" => {
                                            change.definition = Some(self.level(reader)?);
                                            continue;
                                        }
                                        _ => {}
                                    }
                                    reader.skip_element()?;
                                }
                                list.overrides.push(change);
                                continue;
                            }
                            _ => {}
                        }
                        reader.skip_element()?;
                    }
                    numbering.set_list(list);
                }
                _ => numbering.extra.push(Arc::new(self.read_element(reader)?)),
            }
        }
        Ok(numbering)
    }

    fn definition(&mut self, reader: &mut Reader<'_>) -> Result<AbstractList> {
        let mut definition = AbstractList {
            id: int(reader, "abstractNumId").unwrap_or(0),
            kind: None,
            name: None,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: reader
                .raw_attr("restartNumberingAfterBreak")
                .map(|value| on_off(Some(value))),
            levels: Vec::new(),
            extra: Vec::new(),
        };
        while let Some(start) = reader.next_child()? {
            match start.local {
                "nsid" => definition.number_id = value(reader),
                "multiLevelType" => {
                    definition.kind = reader.raw_attr("val").and_then(ListKind::parse)
                }
                "tmpl" => definition.template = value(reader),
                "name" => definition.name = value(reader),
                "styleLink" => definition.style_link = value(reader),
                "numStyleLink" => definition.number_style_link = value(reader),
                "lvl" => {
                    definition.levels.push(self.level(reader)?);
                    continue;
                }
                _ => {
                    definition.extra.push(Arc::new(self.read_element(reader)?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(definition)
    }

    fn level(&mut self, reader: &mut Reader<'_>) -> Result<Level> {
        let mut level = Level::new(int(reader, "ilvl").unwrap_or(0), NumberFormat::Decimal, "");
        // A level starts at 0 unless it says otherwise.
        level.start = 0;
        level.tentative = reader
            .raw_attr("tentative")
            .is_some_and(|value| on_off(Some(value)));
        level.template = reader.attr("tplc").map(Str::from);
        while let Some(start) = reader.next_child()? {
            if start.is(Ns::MC, "AlternateContent") {
                // The formats of newer programs: the first choice has the pattern.
                let element = reader.read_element()?;
                if let Some(format) = element.descendant(W, "numFmt") {
                    level.format = format
                        .attr("val")
                        .and_then(NumberFormat::parse)
                        .unwrap_or(NumberFormat::Decimal);
                    level.custom_format = format.attr("format").map(Str::from);
                }
                continue;
            }
            match start.local {
                "start" => level.start = int(reader, "val").unwrap_or(0),
                "numFmt" => {
                    level.format = reader
                        .raw_attr("val")
                        .and_then(NumberFormat::parse)
                        .unwrap_or(NumberFormat::Decimal);
                    level.custom_format = reader.attr("format").map(Str::from);
                }
                "lvlRestart" => level.restart = int(reader, "val"),
                "pStyle" => level.style = value(reader),
                "isLgl" => level.legal = on_off(reader.raw_attr("val")),
                "suff" => {
                    level.suffix = reader
                        .raw_attr("val")
                        .and_then(LevelSuffix::parse)
                        .unwrap_or(LevelSuffix::Tab)
                }
                "lvlText" => level.text = value(reader).unwrap_or_default(),
                "lvlPicBulletId" => level.picture = int(reader, "val"),
                "legacy" => {
                    level.legacy = Some(Arc::new(reader.read_element()?));
                    continue;
                }
                "lvlJc" => {
                    level.justification = reader
                        .raw_attr("val")
                        .and_then(Justification::parse)
                        .unwrap_or(Justification::Start);
                }
                "pPr" => {
                    level.paragraph = Arc::new(self.paragraph_props(reader, &mut Ends::default())?);
                    continue;
                }
                "rPr" => {
                    level.run = Arc::new(self.run_props(reader)?);
                    continue;
                }
                _ => {}
            }
            reader.skip_element()?;
        }
        Ok(level)
    }

    /// The footnotes or endnotes. Their stories are known before any text refers to them.
    pub fn notes(&mut self, reader: &mut Reader<'_>, endnote: bool) -> Result<Vec<Note>> {
        let mut notes = Vec::new();
        reader.root()?;
        while let Some(start) = reader.next_child()? {
            if !matches!(start.local, "footnote" | "endnote") {
                reader.skip_element()?;
                continue;
            }
            let id = int(reader, "id").unwrap_or(0);
            let separator = reader
                .attr("type")
                .filter(|kind| kind != "normal")
                .map(Str::from);
            let kind = match (&separator, endnote) {
                (Some(_), _) => StoryKind::NoteSeparator,
                (None, true) => StoryKind::Endnote,
                (None, false) => StoryKind::Footnote,
            };
            let story = self.add_story(kind);
            self.story(reader, story, kind)?;
            if separator.is_none() {
                self.notes.insert((endnote, id), story);
            }
            notes.push(Note {
                id,
                separator,
                story,
            });
        }
        Ok(notes)
    }

    pub fn comments(&mut self, reader: &mut Reader<'_>) -> Result<Vec<Comment>> {
        let mut comments = Vec::new();
        reader.root()?;
        while let Some(start) = reader.next_child()? {
            if start.local != "comment" {
                reader.skip_element()?;
                continue;
            }
            let comment = Comment {
                id: int(reader, "id").unwrap_or(0),
                author: author(reader),
                initials: reader.attr("initials").map(Str::from),
                story: self.add_story(StoryKind::Comment),
                parent: None,
                done: false,
                durable_id: None,
            };
            self.story(reader, comment.story, StoryKind::Comment)?;
            comments.push(comment);
        }
        Ok(comments)
    }
}

impl PartWriter<'_> {
    pub fn styles(&mut self, styles: &Styles) {
        self.root("styles");
        self.out.start(W, "docDefaults").start(W, "rPrDefault");
        self.run_props(&styles.run_defaults);
        self.out.end().start(W, "pPrDefault");
        self.plain_paragraph_props(&styles.paragraph_defaults);
        self.out.end().end();
        if let Some(latent) = &styles.latent {
            self.element(latent);
        }
        for style in styles.iter() {
            self.style(style);
        }
        self.out.end();
    }

    fn style(&mut self, style: &Style) {
        self.out
            .start(W, "style")
            .attr_ns(W, "type", style.kind.name());
        if style.default {
            self.out.attr_ns(W, "default", "1");
        }
        if style.custom {
            self.out.attr_ns(W, "customStyle", "1");
        }
        self.out
            .attr_ns(W, "styleId", &style.id)
            .val(W, "name", &style.name);
        for (name, text) in [
            ("aliases", &style.aliases),
            ("basedOn", &style.based_on),
            ("next", &style.next),
            ("link", &style.link),
        ] {
            if let Some(text) = text {
                self.out.val(W, name, text);
            }
        }
        let flags = |writer: &mut Self, flags: &[(&str, bool)]| {
            for (name, _) in flags.iter().filter(|(_, on)| *on) {
                writer.out.empty(W, name);
            }
        };
        flags(
            self,
            &[
                ("autoRedefine", style.auto_redefine),
                ("hidden", style.hidden),
            ],
        );
        if let Some(priority) = style.priority {
            self.out
                .start(W, "uiPriority")
                .attr_int(W, "val", priority.into())
                .end();
        }
        flags(
            self,
            &[
                ("semiHidden", style.semi_hidden),
                ("unhideWhenUsed", style.unhide_when_used),
                ("qFormat", style.quick),
                ("locked", style.locked),
            ],
        );
        for element in &style.extra {
            self.element(element);
        }
        self.style_part(&style.props);
        for (part, props) in &style.parts {
            self.out
                .start(W, "tblStylePr")
                .attr_ns(W, "type", part.name());
            self.style_part(props);
            self.out.end();
        }
        self.out.end();
    }

    fn style_part(&mut self, part: &StylePart) {
        self.plain_paragraph_props(&part.paragraph);
        self.run_props(&part.run);
        if !part.table.is_empty() {
            self.table_props(&part.table);
        }
        if !part.row.is_empty() {
            self.row_props_element(&part.row);
        }
        if !part.cell.is_empty() {
            self.cell_props(&part.cell);
        }
    }

    pub fn numbering(&mut self, numbering: &Numbering) {
        self.root("numbering");
        for (_, picture) in &numbering.pictures {
            self.element(picture);
        }
        for definition in numbering.definitions() {
            self.out
                .start(W, "abstractNum")
                .attr_int(W, "abstractNumId", definition.id.into());
            if let Some(restart) = definition.restart_after_break {
                self.out.attr_ns(
                    Ns::W15,
                    "restartNumberingAfterBreak",
                    if restart { "1" } else { "0" },
                );
            }
            if let Some(id) = &definition.number_id {
                self.out.val(W, "nsid", id);
            }
            if let Some(kind) = definition.kind {
                self.out.val(W, "multiLevelType", kind.name());
            }
            for (name, text) in [
                ("tmpl", &definition.template),
                ("name", &definition.name),
                ("styleLink", &definition.style_link),
                ("numStyleLink", &definition.number_style_link),
            ] {
                if let Some(text) = text {
                    self.out.val(W, name, text);
                }
            }
            for level in &definition.levels {
                self.level(level);
            }
            for element in &definition.extra {
                self.element(element);
            }
            self.out.end();
        }
        for list in numbering.lists() {
            self.out
                .start(W, "num")
                .attr_int(W, "numId", list.id.into());
            self.out
                .start(W, "abstractNumId")
                .attr_int(W, "val", list.definition.into())
                .end();
            for change in &list.overrides {
                self.out
                    .start(W, "lvlOverride")
                    .attr_int(W, "ilvl", change.level.into());
                if let Some(start) = change.start {
                    self.out
                        .start(W, "startOverride")
                        .attr_int(W, "val", start.into())
                        .end();
                }
                if let Some(level) = &change.definition {
                    self.level(level);
                }
                self.out.end();
            }
            self.out.end();
        }
        for element in &numbering.extra {
            self.element(element);
        }
        self.out.end();
    }

    fn level(&mut self, level: &Level) {
        self.out
            .start(W, "lvl")
            .attr_int(W, "ilvl", level.level.into());
        if let Some(template) = &level.template {
            self.out.attr_ns(W, "tplc", template);
        }
        if level.tentative {
            self.out.attr_ns(W, "tentative", "1");
        }
        self.out
            .start(W, "start")
            .attr_int(W, "val", level.start.into())
            .end();
        self.out
            .start(W, "numFmt")
            .attr_ns(W, "val", level.format.name());
        if let Some(format) = &level.custom_format {
            self.out.attr_ns(W, "format", format);
        }
        self.out.end();
        if let Some(restart) = level.restart {
            self.out
                .start(W, "lvlRestart")
                .attr_int(W, "val", restart.into())
                .end();
        }
        if let Some(style) = &level.style {
            self.out.val(W, "pStyle", style);
        }
        if level.legal {
            self.out.empty(W, "isLgl");
        }
        if level.suffix != LevelSuffix::Tab {
            self.out.val(W, "suff", level.suffix.name());
        }
        self.out.val(W, "lvlText", &level.text);
        if let Some(picture) = level.picture {
            self.out
                .start(W, "lvlPicBulletId")
                .attr_int(W, "val", picture.into())
                .end();
        }
        if let Some(legacy) = &level.legacy {
            self.element(legacy);
        }
        self.out.val(W, "lvlJc", level.justification.name());
        self.plain_paragraph_props(&level.paragraph);
        self.run_props(&level.run);
        self.out.end();
    }

    pub fn notes(&mut self, notes: &[Note], endnotes: bool) {
        self.root(if endnotes { "endnotes" } else { "footnotes" });
        for note in notes {
            let Some(&id) = self.names.notes.get(&note.story) else {
                continue;
            };
            let Some(story) = self.document.story(note.story) else {
                continue;
            };
            self.out
                .start(W, if endnotes { "endnote" } else { "footnote" });
            if let Some(separator) = &note.separator {
                self.out.attr_ns(W, "type", separator);
            }
            self.out.attr_int(W, "id", id.into());
            self.blocks(&story.blocks);
            self.out.end();
        }
        self.out.end();
    }

    pub fn comments(&mut self, comments: &[Comment]) {
        self.root("comments");
        for comment in comments {
            let Some(story) = self.document.story(comment.story) else {
                continue;
            };
            self.out
                .start(W, "comment")
                .attr_int(W, "id", comment.id.into())
                .attr_ns(W, "author", &comment.author.name);
            if let Some(date) = &comment.author.date {
                self.out.attr_ns(W, "date", date);
            }
            if let Some(initials) = &comment.initials {
                self.out.attr_ns(W, "initials", initials);
            }
            let mut blocks = story.blocks.clone();
            // The threads name a comment by its last paragraph.
            if let (Some(id), Some(last)) =
                (self.names.comments.get(&comment.story), blocks.last_mut())
            {
                if let Block::Paragraph(paragraph) = Arc::make_mut(last) {
                    paragraph.id = Some(*id);
                }
            }
            self.blocks(&blocks);
            self.out.end();
        }
        self.out.end();
    }
}
