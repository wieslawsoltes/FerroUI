//! What a click on a shape or on a link in a text does.

use crate::model::{Presentation, Sheet};
use ferroui_drawingml::text::Hyperlink;

/// The target of a click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkAction {
    Next,
    Previous,
    First,
    Last,
    /// The slide that was seen before this one.
    LastViewed,
    End,
    /// A slide by its index.
    Slide(usize),
    /// A custom show; whether the show comes back to this slide after it.
    CustomShow {
        id: u32,
        returns: bool,
    },
    /// An address on the web, a file, or an address of mail.
    Open(String),
    /// A program, which this crate does not run.
    Program(String),
    /// A macro of the presentation by its name.
    Macro(String),
    /// Plays or stops the sound or the video of the shape.
    Media,
    /// Only a sound, or nothing.
    None,
}

impl LinkAction {
    /// What a link of a sheet does.
    pub fn of(link: &Hyperlink, sheet: &Sheet, presentation: &Presentation) -> Self {
        let relationship = link.relationship().filter(|id| !id.is_empty());
        let target = || sheet.relationships.get(relationship.as_deref()?);
        let Some(action) = link.action() else {
            return target().map_or(LinkAction::None, |target| LinkAction::Open(target.target.to_string()));
        };
        let rest = action.strip_prefix("ppaction://").unwrap_or(action);
        let (name, query) = rest.split_once('?').unwrap_or((rest, ""));
        let parameter = |name: &str| {
            query
                .split('&')
                .find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))
        };
        match name {
            "hlinkshowjump" => match parameter("jump") {
                Some("nextslide") => LinkAction::Next,
                Some("previousslide") => LinkAction::Previous,
                Some("firstslide") => LinkAction::First,
                Some("lastslide") => LinkAction::Last,
                Some("lastslideviewed") => LinkAction::LastViewed,
                Some("endshow") => LinkAction::End,
                _ => LinkAction::None,
            },
            "hlinksldjump" => {
                let uri = relationship.as_deref().and_then(|id| sheet.resolve(id));
                let index = uri.and_then(|uri| presentation.index_of_part(&uri));
                index.map_or(LinkAction::None, LinkAction::Slide)
            }
            "customshow" => match parameter("id").and_then(|id| id.parse().ok()) {
                Some(id) => LinkAction::CustomShow { id, returns: parameter("return") == Some("true") },
                None => LinkAction::None,
            },
            "macro" => LinkAction::Macro(parameter("name").unwrap_or_default().to_owned()),
            "program" => {
                let name = target().map(|target| target.target.to_string());
                LinkAction::Program(name.or_else(|| parameter("name").map(str::to_owned)).unwrap_or_default())
            }
            "media" => LinkAction::Media,
            "hlinkfile" | "hlinkpres" | "ole" => {
                target().map_or(LinkAction::None, |target| LinkAction::Open(target.target.to_string()))
            }
            _ => LinkAction::None,
        }
    }

    /// The action in a file. What leads to a part or an address needs a relationship too.
    pub fn action(&self) -> Option<String> {
        let jump = |name: &str| Some(format!("ppaction://hlinkshowjump?jump={name}"));
        match self {
            LinkAction::Next => jump("nextslide"),
            LinkAction::Previous => jump("previousslide"),
            LinkAction::First => jump("firstslide"),
            LinkAction::Last => jump("lastslide"),
            LinkAction::LastViewed => jump("lastslideviewed"),
            LinkAction::End => jump("endshow"),
            LinkAction::Slide(_) => Some("ppaction://hlinksldjump".into()),
            LinkAction::CustomShow { id, returns } => {
                let back = if *returns { "&return=true" } else { "" };
                Some(format!("ppaction://customshow?id={id}{back}"))
            }
            LinkAction::Open(_) => None,
            LinkAction::Program(_) => Some("ppaction://program".into()),
            LinkAction::Macro(name) => Some(format!("ppaction://macro?name={name}")),
            LinkAction::Media => Some("ppaction://media".into()),
            LinkAction::None => Some("ppaction://noaction".into()),
        }
    }
}
