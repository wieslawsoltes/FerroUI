//! Bullets, numbers and levels of paragraphs.

use super::Editor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::text::{
    AutoNumber, Bullet, BulletColor, BulletFont, BulletSize, ParagraphProperties, TabStop, TextBody, TextFont,
};
use std::sync::Arc;

/// What stands in front of paragraphs.
#[derive(Clone, Debug, PartialEq)]
pub enum ListKind {
    /// A character of a font; `None` is the font of the text.
    Bullet(char, Option<&'static str>),
    Number(AutoNumber, Option<u32>),
    Picture(Box<Blip>),
}

impl ListKind {
    /// The bullets of the gallery.
    pub const BULLETS: [Self; 7] = [
        Self::Bullet('•', Some("Arial")),
        Self::Bullet('o', Some("Courier New")),
        Self::Bullet('§', Some("Wingdings")),
        Self::Bullet('q', Some("Wingdings")),
        Self::Bullet('v', Some("Wingdings")),
        Self::Bullet('Ø', Some("Wingdings")),
        Self::Bullet('ü', Some("Wingdings")),
    ];

    /// The numbers of the gallery.
    pub const NUMBERS: [Self; 7] = [
        Self::Number(AutoNumber::ArabicPeriod, None),
        Self::Number(AutoNumber::ArabicParenRight, None),
        Self::Number(AutoNumber::RomanUpperPeriod, None),
        Self::Number(AutoNumber::AlphaUpperPeriod, None),
        Self::Number(AutoNumber::AlphaLowerParenRight, None),
        Self::Number(AutoNumber::AlphaLowerPeriod, None),
        Self::Number(AutoNumber::RomanLowerPeriod, None),
    ];

    /// How far the text stands behind the bullet, in EMU, for text of a size.
    fn indent(&self, size: i32) -> i64 {
        let wide = matches!(self, ListKind::Number(..));
        match (size, wide) {
            (..2_000, false) => 285_750,
            (..2_000, true) | (..2_800, false) => 342_900,
            (..2_800, true) | (..4_000, false) => 457_200,
            (..3_200, true) => 514_350,
            (..5_400, false) => 571_500,
            (..4_400, true) => 742_950,
            (..8_000, false) => 857_250,
            _ => 1_143_000,
        }
    }

    /// The bullet as paragraphs have it.
    pub fn bullet(&self) -> Bullet {
        match self {
            ListKind::Bullet(character, _) => Bullet::Character(character.to_string().as_str().into()),
            ListKind::Number(scheme, start) => Bullet::Auto { scheme: *scheme, start: *start },
            ListKind::Picture(blip) => Bullet::Picture(blip.clone()),
        }
    }
}

/// Takes the bullet of a paragraph away, and the room for it.
pub(super) fn remove_bullet(own: &mut ParagraphProperties) {
    (own.margin_start, own.indent) = (Some(0), Some(0));
    (own.bullet, own.bullet_font) = (Some(Bullet::None), None);
}

/// The step between two levels of a list.
const LEVEL: i64 = 457_200;

/// Puts bullets in front of all paragraphs of a text that inherits none.
pub(super) fn give_bullets(text: &mut TextBody) {
    for paragraph in &mut text.paragraphs {
        let own = Arc::make_mut(&mut Arc::make_mut(paragraph).properties);
        let (kind, level) = (&ListKind::BULLETS[0], own.level() as i64);
        let indent = kind.indent(1_800);
        (own.bullet, own.bullet_font) = (Some(kind.bullet()), Some(BulletFont::Own(TextFont::new("Arial"))));
        (own.margin_start, own.indent) = (Some(indent + level * LEVEL), Some(-indent));
    }
}

impl Editor {
    /// Puts bullets or numbers in front of the selected paragraphs, or takes them away.
    pub fn set_list(&mut self, kind: Option<&ListKind>) -> bool {
        self.change_paragraphs("Bullets and Numbering", |own, resolved| {
            let Some(kind) = kind else { return remove_bullet(own) };
            let had_bullet = !matches!(resolved.bullet, None | Some(Bullet::None));
            own.bullet = Some(kind.bullet());
            own.bullet_font = match kind {
                ListKind::Bullet(_, Some(font)) => Some(BulletFont::Own(TextFont::new(font))),
                _ => Some(BulletFont::Own(TextFont::new("+mj-lt"))),
            };
            let size = resolved.characters.as_ref().and_then(|characters| characters.size).unwrap_or(1_800);
            let (indent, level) = (kind.indent(size), own.level() as i64);
            // A list that has room for its bullets keeps it, unless numbers need more.
            let has_room = had_bullet && resolved.indent.is_some_and(|own| -own >= indent.min(228_600));
            if !has_room {
                own.margin_start = Some(indent + level * LEVEL);
                own.indent = Some(-indent);
            }
        })
    }

    /// Bullets for the selected paragraphs, or none when all of them have some.
    pub fn toggle_bullets(&mut self) -> bool {
        let bullet = self.text_format().paragraph.bullet;
        if matches!(bullet, Some(Bullet::Character(_) | Bullet::Picture(_))) {
            return self.set_list(None);
        }
        // Where the layout has a bullet, it comes back.
        let inherited = self.change_paragraphs_to_inherited();
        inherited || self.set_list(Some(&ListKind::BULLETS[0]))
    }

    /// Lets paragraphs of a placeholder have the bullets of its layout again. `false` when there are
    /// none.
    fn change_paragraphs_to_inherited(&mut self) -> bool {
        self.run("Bullets and Numbering", None, |editor| {
            editor.change_paragraphs("Bullets and Numbering", |own, _| {
                (own.bullet, own.bullet_font, own.bullet_size) = (None, None, None);
                (own.margin_start, own.indent) = (None, None);
            }) && matches!(editor.text_format().paragraph.bullet, Some(Bullet::Character(_) | Bullet::Picture(_)))
        })
    }

    pub fn toggle_numbers(&mut self) -> bool {
        match self.text_format().paragraph.bullet {
            Some(Bullet::Auto { .. }) => self.set_list(None),
            _ => self.set_list(Some(&ListKind::NUMBERS[0])),
        }
    }

    /// The size of the bullets beside the text, in thousandths of a percent.
    pub fn set_bullet_size(&mut self, percent: i32) -> bool {
        let size = (percent != 100_000).then(|| BulletSize::Percent(percent.clamp(25_000, 400_000)));
        self.change_paragraphs("Bullets and Numbering", |own, _| own.bullet_size.clone_from(&size))
    }

    /// The color of the bullets, or `None` for the one of the text.
    pub fn set_bullet_color(&mut self, color: Option<&DrawingColor>) -> bool {
        let color = color.map_or(BulletColor::Text, |color| BulletColor::Own(color.clone()));
        self.change_paragraphs("Bullets and Numbering", |own, _| own.bullet_color = Some(color.clone()))
    }

    /// The number the selected paragraphs with numbers begin with.
    pub fn start_numbers_at(&mut self, number: u32) -> bool {
        let start = (number > 1).then_some(number.min(32_767));
        self.change_paragraphs("Bullets and Numbering", |own, resolved| {
            if let Some(Bullet::Auto { scheme, .. }) = resolved.bullet {
                own.bullet = Some(Bullet::Auto { scheme, start });
            }
        })
    }

    /// Moves the tab stop `at` a place of the selected paragraphs to `tab`, or takes it away. Without
    /// `at` a new one is set.
    pub fn change_tab(&mut self, at: Option<i64>, tab: Option<TabStop>) -> bool {
        self.change_paragraphs("Tabs", |own, resolved| {
            let mut tabs = resolved.tabs.as_deref().unwrap_or_default().to_vec();
            tabs.retain(|other| Some(other.position) != at && tab.is_none_or(|tab| tab.position != other.position));
            tabs.extend(tab);
            tabs.sort_by_key(|tab| tab.position);
            own.tabs = Some(tabs.into());
        })
    }

    /// Moves the selected paragraphs one level down or up.
    pub fn indent(&mut self, deeper: bool) -> bool {
        if self.diagram_node().is_some() {
            return if deeper { self.demote_diagram_node() } else { self.promote_diagram_node() };
        }
        self.change_paragraphs("Indent", |own, _| {
            let (level, step) = (own.level(), if deeper { 1 } else { -1 });
            let next = (level as i64 + step).clamp(0, 8);
            if next == level as i64 {
                return;
            }
            own.level = (next > 0).then_some(next as u8);
            // A margin of its own moves with the level.
            if let Some(margin) = &mut own.margin_start {
                *margin = (*margin + step * LEVEL).max(-own.indent.unwrap_or(0)).max(0);
            }
        })
    }

    /// The tab key: a tab, or another level at the start of a paragraph and for whole paragraphs.
    pub fn tab(&mut self, backward: bool) -> bool {
        if self.is_in_equation() {
            return self.next_in_equation(!backward);
        }
        let Some((place, selection, body)) = self.edited_text() else { return false };
        if place.cell.is_some() {
            return self.next_cell(!backward, true);
        }
        let range = selection.to_range();
        let at_start =
            selection.is_caret() && range.start.offset == 0 && !body.paragraphs[range.start.paragraph].is_empty();
        let in_list = self.text_format().paragraph.bullet.is_some_and(|bullet| bullet != Bullet::None);
        let has_bullet_start = selection.is_caret() && range.start.offset == 0 && in_list;
        if backward || at_start || has_bullet_start || range.start.paragraph != range.end.paragraph {
            return self.indent(!backward);
        }
        self.insert_text("\t")
    }

    /// Moves the selected paragraphs in front of the one before them, or behind the next one.
    pub fn move_paragraphs(&mut self, down: bool) -> bool {
        self.run("Move Paragraph", None, |editor| {
            let Some((place, selection, _)) = editor.edited_text() else { return false };
            let moved = editor.change_body(place, |body| {
                let range = body.paragraphs_in(selection.to_range());
                let is_possible = if down { range.end < body.paragraphs.len() } else { range.start > 0 };
                if !is_possible {
                    return false;
                }
                match down {
                    true => body.paragraphs[range.start..=range.end].rotate_right(1),
                    false => body.paragraphs[range.start - 1..range.end].rotate_left(1),
                }
                true
            });
            if moved != Some(true) {
                return false;
            }
            let mut text = selection;
            for position in [&mut text.anchor, &mut text.focus] {
                position.paragraph = if down { position.paragraph + 1 } else { position.paragraph - 1 };
            }
            editor.state.selection.text = Some(text);
            true
        })
    }
}
