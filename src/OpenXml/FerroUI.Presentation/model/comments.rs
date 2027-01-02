//! Comments on slides and the threads of their answers.
//!
//! There are two forms of them in files: the one of the standard, which every version reads, and the
//! threaded one of newer versions. A document keeps the form it has; a new one gets the first one
//! until a comment is resolved, which only the second one can say.

use super::{Presentation, Sheet};
use ferroui_drawingml::named_enum;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::{ct, rel, Element, Ns, Relationships, SmallStr};
use std::hash::{BuildHasher, Hash};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

named_enum! {
    pub enum CommentStatus { Active = "active", Resolved = "resolved", Closed = "closed" }
}

/// Someone who wrote comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentAuthor {
    /// A number, or a GUID in the threaded form.
    pub id: SmallStr,
    pub name: String,
    pub initials: String,
    /// The account of the author and the service it is from.
    pub user: Option<SmallStr>,
    pub provider: Option<SmallStr>,
    /// The highest number of a comment of the author, and the author's color.
    last: u32,
    color: u32,
}

/// A comment or an answer to one.
#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    /// Unique in the document.
    pub id: SmallStr,
    /// The [`id`](CommentAuthor::id) of the author.
    pub author: SmallStr,
    /// The time in the form of ISO 8601.
    pub created: SmallStr,
    pub text: TextBody,
    /// On the slide, in EMU.
    pub position: Option<(i64, i64)>,
    /// The shape the comment is about.
    pub shape: Option<u32>,
    pub status: CommentStatus,
    pub replies: Vec<Comment>,
    /// The element in the file, for what is in none of the fields.
    element: Option<Arc<Element>>,
}

impl Comment {
    pub fn new(id: &str, author: &str, created: &str, text: &str) -> Self {
        Self {
            id: id.into(),
            author: author.into(),
            created: created.into(),
            text: TextBody::new(text),
            position: None,
            shape: None,
            status: CommentStatus::Active,
            replies: Vec::new(),
            element: None,
        }
    }
}

/// What a comment says.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Said {
    author: String,
    created: SmallStr,
    text: String,
    status: CommentStatus,
    replies: Vec<Said>,
}

impl Said {
    fn of(comment: &Comment, authors: &[CommentAuthor]) -> Self {
        let author = authors.iter().find(|author| author.id == comment.author);
        Self {
            author: author.map(|author| author.name.clone()).unwrap_or_default(),
            created: comment.created.clone(),
            text: comment.text.text(),
            status: comment.status,
            replies: comment.replies.iter().map(|reply| Self::of(reply, authors)).collect(),
        }
    }

    /// Whether it is the same comment, whose text and answers can have changed.
    fn is_same_comment(&self, other: &Self) -> bool {
        (&self.author, &self.created) == (&other.author, &other.created)
    }
}

/// The unit of places in the standard form: 1/576 of an inch.
const UNIT: f64 = 1_587.5;
const THREADING: &str = "{C676402C-5697-4E1C-873F-D02D1690AC5C}";

/// A new GUID in braces. It has to differ from others and not to be a secret; `salt` is anything
/// that is not the same each time the program runs.
pub(crate) fn new_guid(salt: impl Hash) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let random = std::hash::RandomState::new();
    let part = |index: u8| random.hash_one((index, COUNT.fetch_add(1, Ordering::Relaxed), &salt));
    let (one, two) = (part(0), part(1));
    format!(
        "{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}",
        one >> 32,
        one >> 16 & 0xFFFF,
        one & 0xFFF,
        two >> 48 & 0x3FFF | 0x8000,
        two & 0xFFFF_FFFF_FFFF
    )
}

fn p(local: &str) -> Element {
    Element::new(Ns::P, local)
}

fn m(local: &str) -> Element {
    Element::new(Ns::P188, local)
}

/// The identifier of a comment in the standard form: its author and its number.
fn number_id(author: &str, index: &str) -> SmallStr {
    SmallStr::new(&format!("{author}/{index}"))
}

fn read_standard(list: &Element) -> Vec<Comment> {
    let mut comments: Vec<Comment> = Vec::new();
    for element in list.elements().filter(|element| element.local == "cm") {
        let author = element.attr("authorId").unwrap_or("0");
        let text = element.child_local("text").map(Element::text).unwrap_or_default();
        let id = number_id(author, element.attr("idx").unwrap_or("0"));
        let mut comment = Comment::new(&id, author, element.attr("dt").unwrap_or_default(), &text);
        let position = element.child_local("pos");
        let length = |name| position.and_then(|position| position.attr(name)?.trim().parse::<f64>().ok());
        comment.position =
            length("x").zip(length("y")).map(|(x, y)| ((x * UNIT).round() as i64, (y * UNIT).round() as i64));
        let parent = element
            .child_local("extLst")
            .and_then(|extensions| ferroui_drawingml::xml::extension(extensions, THREADING))
            .and_then(|threading| threading.child_local("parentCm"))
            .map(|parent| number_id(parent.attr("authorId").unwrap_or("0"), parent.attr("idx").unwrap_or("0")));
        comment.element = Some(Arc::new(element.clone()));
        let thread = parent.and_then(|parent| comments.iter_mut().find(|comment| comment.id == parent));
        match thread {
            Some(thread) => thread.replies.push(comment),
            None => comments.push(comment),
        }
    }
    comments
}

fn write_standard(comments: &[Comment]) -> Element {
    let mut list = p("cmLst").with_declaration(Ns::A).with_declaration(Ns::R).with_declaration(Ns::P);
    let mut write = |comment: &Comment, thread: Option<&Comment>| {
        let (author, index) = comment.id.split_once('/').unwrap_or((&comment.author, "1"));
        let mut element = p("cm").with_attr("authorId", author);
        element.put("dt", Some(&comment.created).filter(|created| !created.is_empty()));
        element.put("idx", Some(index));
        let position = comment.position.or_else(|| thread?.position);
        let (x, y) = position.unwrap_or((15_875, 15_875));
        let unit = |length: i64| (length as f64 / UNIT).round().to_string();
        element.push(p("pos").with_attr("x", unit(x)).with_attr("y", unit(y)));
        element.push(p("text").with_text(comment.text.text()));
        let mut threading = Element::new(Ns::P15, "threadingInfo").with_attr("timeZoneBias", "0");
        if let Some((author, index)) = thread.and_then(|thread| thread.id.split_once('/')) {
            let parent = Element::new(Ns::P15, "parentCm");
            threading.push(parent.with_attr("authorId", author).with_attr("idx", index));
        }
        let extension = p("ext").with_attr("uri", THREADING).with_child(threading);
        element.push(p("extLst").with_child(extension));
        list.push(element);
    };
    for comment in comments {
        write(comment, None);
        comment.replies.iter().for_each(|reply| write(reply, Some(comment)));
    }
    list
}

fn read_threaded(list: &Element) -> Vec<Comment> {
    fn read(element: &Element) -> Comment {
        let text = |name| element.attr(name).unwrap_or_default();
        let mut comment = Comment::new(text("id"), text("authorId"), text("created"), "");
        if let Some(body) = element.child_local("txBody") {
            comment.text = TextBody::read(body);
        }
        comment.status = element.named("status").unwrap_or(CommentStatus::Active);
        comment.position =
            element.child_local("pos").and_then(|position| Some((position.emu("x")?, position.emu("y")?)));
        let anchor = element.child_local("deMkLst").or_else(|| element.child_local("txMkLst"));
        comment.shape = anchor.and_then(|anchor| {
            let is_mark = |mark: &&Element| mark.local.ends_with("Mk") && mark.attr("id").is_some();
            let last = anchor.elements().rfind(is_mark);
            last?.attr("id")?.trim().parse().ok()
        });
        let replies = element.child_local("replyLst").into_iter().flat_map(Element::elements);
        comment.replies = replies.filter(|reply| reply.local == "reply").map(read).collect();
        comment.element = Some(Arc::new(element.clone()));
        comment
    }
    list.elements().filter(|element| element.local == "cm").map(read).collect()
}

/// `slide` is the identifier of the slide, and its creation identifier, which marks lead to.
fn write_threaded(comments: &[Comment], slide: (u32, u32)) -> Element {
    const ORDER: [&str; 8] = ["sldMkLst", "deMkLst", "txMkLst", "unknownAnchor", "pos", "replyLst", "txBody", "extLst"];
    fn write(comment: &Comment, local: &str) -> Element {
        // What is not in the fields stays as it was.
        let mut element = comment.element.as_deref().filter(|known| known.ns == Ns::P188).cloned();
        let element = element.get_or_insert_with(|| m(local));
        element.put("id", Some(&comment.id));
        element.put("authorId", Some(&comment.author));
        let status = (comment.status != CommentStatus::Active).then_some(comment.status);
        element.put_named("status", status);
        element.put("created", Some(&comment.created));
        let replies = (!comment.replies.is_empty())
            .then(|| m("replyLst").with_children(comment.replies.iter().map(|reply| write(reply, "reply"))));
        set_child(element, &ORDER, &["replyLst"], replies);
        set_child(element, &ORDER, &["txBody"], Some(comment.text.write(Ns::P188, "txBody")));
        element.clone()
    }
    let mut list = m("cmLst").with_declaration(Ns::A).with_declaration(Ns::R).with_declaration(Ns::P188);
    for comment in comments {
        let mut element = write(comment, "cm");
        let was_about = comment
            .element
            .as_deref()
            .filter(|known| known.ns == Ns::P188)
            .map(|known| read_threaded(&m("cmLst").with_child(known.clone())).pop().and_then(|known| known.shape));
        if was_about != Some(comment.shape) {
            let document = Element::new(Ns::PC, "docMk");
            let mark = Element::new(Ns::PC, "sldMk");
            let mark = mark.with_attr("cId", slide.1.to_string()).with_attr("sldId", slide.0.to_string());
            let anchor = match comment.shape {
                Some(shape) => Element::new(Ns::OAC, "deMkLst")
                    .with_children([document, mark])
                    .with_child(Element::new(Ns::OAC, "spMk").with_attr("id", shape.to_string())),
                None => Element::new(Ns::PC, "sldMkLst").with_children([document, mark]),
            };
            set_child(&mut element, &ORDER, &ORDER[..4], Some(anchor));
        }
        let position =
            comment.position.map(|(x, y)| m("pos").with_attr("x", x.to_string()).with_attr("y", y.to_string()));
        set_child(&mut element, &ORDER, &["pos"], position);
        list.push(element);
    }
    list
}

impl Presentation {
    /// Whether the comments of the document are in the threaded form.
    pub fn has_threaded_comments(&self) -> bool {
        self.package.related(&self.uri, rel::POWER_POINT_AUTHORS).is_some()
    }

    fn part_root(&self, uri: &str) -> Option<Element> {
        self.package.part(uri)?.element().ok()
    }

    pub fn comment_authors(&self) -> Vec<CommentAuthor> {
        let is_threaded = self.has_threaded_comments();
        let kind = if is_threaded { rel::POWER_POINT_AUTHORS } else { rel::COMMENT_AUTHORS };
        let root = self.package.related(&self.uri, kind).and_then(|uri| self.part_root(&uri));
        let read = |author: &Element| CommentAuthor {
            id: author.attr("id").unwrap_or_default().into(),
            name: author.attr("name").unwrap_or_default().to_owned(),
            initials: author.attr("initials").unwrap_or_default().to_owned(),
            user: author.attr("userId").map(SmallStr::new),
            provider: author.attr("providerId").map(SmallStr::new),
            last: author.attr("lastIdx").and_then(|last| last.trim().parse().ok()).unwrap_or(0),
            color: author.attr("clrIdx").and_then(|color| color.trim().parse().ok()).unwrap_or(0),
        };
        root.iter().flat_map(Element::elements).map(read).collect()
    }

    fn set_comment_authors(&mut self, authors: &[CommentAuthor], is_threaded: bool) {
        let (root, kind, stem, content) = match is_threaded {
            true => {
                let mut root =
                    m("authorLst").with_declaration(Ns::A).with_declaration(Ns::R).with_declaration(Ns::P188);
                for author in authors {
                    let element =
                        m("author").with_attr("id", author.id.clone()).with_attr("name", author.name.as_str());
                    let element = element.with_attr("initials", author.initials.as_str());
                    let user = author.user.clone().unwrap_or_else(|| author.name.as_str().into());
                    let provider = author.provider.clone().unwrap_or_else(|| "None".into());
                    root.push(element.with_attr("userId", user).with_attr("providerId", provider));
                }
                (root, rel::POWER_POINT_AUTHORS, "/ppt/authors.xml", ct::POWER_POINT_AUTHORS)
            }
            false => {
                let mut root = p("cmAuthorLst").with_declaration(Ns::A).with_declaration(Ns::R).with_declaration(Ns::P);
                for author in authors {
                    let element =
                        p("cmAuthor").with_attr("id", author.id.clone()).with_attr("name", author.name.as_str());
                    let element = element.with_attr("initials", author.initials.as_str());
                    root.push(
                        element
                            .with_attr("lastIdx", author.last.to_string())
                            .with_attr("clrIdx", author.color.to_string()),
                    );
                }
                (root, rel::COMMENT_AUTHORS, "/ppt/commentAuthors.xml", ct::COMMENT_AUTHORS)
            }
        };
        let uri = self.package.related(&self.uri, kind).unwrap_or_else(|| stem.to_owned());
        let source = Arc::clone(&self.uri);
        Arc::make_mut(&mut self.package).add_related(&source, kind, &uri, content, root.to_part());
    }

    /// The identifier of an author, who is added when nobody has the name yet.
    pub fn comment_author(&mut self, name: &str, initials: &str) -> SmallStr {
        let mut authors = self.comment_authors();
        if let Some(known) = authors.iter().find(|author| author.name == name) {
            return known.id.clone();
        }
        let is_threaded = self.has_threaded_comments();
        let highest = authors.iter().filter_map(|author| author.id.parse::<u32>().ok()).max();
        let id = match is_threaded {
            true => new_guid((name, authors.len())).as_str().into(),
            false => SmallStr::new(&highest.map_or(1, |highest| highest + 1).to_string()),
        };
        let color = authors.len() as u32;
        let (name, initials) = (name.to_owned(), initials.to_owned());
        authors.push(CommentAuthor { id: id.clone(), name, initials, color, ..CommentAuthor::default() });
        self.set_comment_authors(&authors, is_threaded);
        id
    }

    /// A free identifier for a comment of an author.
    pub fn new_comment_id(&mut self, author: &str) -> SmallStr {
        if self.has_threaded_comments() {
            return new_guid((author, self.slides.len())).as_str().into();
        }
        let mut authors = self.comment_authors();
        let Some(known) = authors.iter_mut().find(|known| known.id == author) else { return "0/1".into() };
        known.last += 1;
        let id = number_id(author, &known.last.to_string());
        self.set_comment_authors(&authors, false);
        id
    }

    /// The part with the comments of a slide.
    fn comment_part(&self, slide: &Sheet) -> Option<String> {
        let kind = if self.has_threaded_comments() { rel::POWER_POINT_COMMENT } else { rel::SLIDE_COMMENTS };
        slide.related(kind)
    }

    /// The comments on a slide, with their answers.
    pub fn comments(&self, slide: usize) -> Vec<Comment> {
        let Some(root) = self.comment_part(&self.slide(slide)).and_then(|uri| self.part_root(&uri)) else {
            return Vec::new();
        };
        if root.ns == Ns::P188 {
            read_threaded(&root)
        } else {
            read_standard(&root)
        }
    }

    pub fn set_comments(&mut self, slide: usize, comments: &[Comment]) {
        let is_threaded = self.has_threaded_comments();
        let (kind, content) = match is_threaded {
            true => (rel::POWER_POINT_COMMENT, ct::POWER_POINT_COMMENT),
            false => (rel::SLIDE_COMMENTS, ct::SLIDE_COMMENTS),
        };
        let (Some(id), sheet) = (self.slide_id(slide), self.slide(slide)) else { return };
        let known = self.comment_part(&sheet);
        if comments.is_empty() {
            if known.is_some() {
                self.change_slide(slide, |sheet| {
                    Arc::make_mut(&mut sheet.relationships).retain(|relationship| &*relationship.rel_type != kind);
                });
            }
            return;
        }
        let root = match is_threaded {
            true => write_threaded(comments, (id, sheet.creation_id().unwrap_or(0))),
            false => write_standard(comments),
        };
        let uri = known.clone().unwrap_or_else(|| {
            let stem = if is_threaded { "/ppt/comments/modernComment_" } else { "/ppt/comments/comment" };
            self.package.free_uri(stem, "xml")
        });
        self.add_part(&uri, content, root.to_part(), Some(Relationships::default()));
        if known.is_none() {
            self.change_slide(slide, |sheet| sheet.relate(kind, &uri));
        }
    }

    /// What is said in the comments on a slide and by whom, without the numbers that a file gives them.
    pub(super) fn said_on(&self, slide: usize) -> Vec<Said> {
        let authors = self.comment_authors();
        self.comments(slide).iter().map(|comment| Said::of(comment, &authors)).collect()
    }

    /// Puts the comments of a slide of another version of the presentation in the place of those here.
    pub(super) fn take_comments(&mut self, other: &Presentation, own: usize, theirs: usize) {
        let mut comments = other.comments(theirs);
        if other.has_threaded_comments() && !comments.is_empty() {
            self.use_threaded_comments();
        }
        let (authors, people) = (self.comment_authors(), other.comment_authors());
        let known: Vec<(Said, SmallStr)> = (self.comments(own).iter())
            .flat_map(|comment| std::iter::once(comment).chain(&comment.replies))
            .map(|comment| (Said::of(comment, &authors), comment.id.clone()))
            .collect();
        let is_same_form = other.has_threaded_comments() == self.has_threaded_comments();
        for comment in &mut comments {
            self.adopt(comment, &people, &known, is_same_form);
            for reply in &mut comment.replies {
                self.adopt(reply, &people, &known, is_same_form);
            }
        }
        self.set_comments(own, &comments);
    }

    /// Gives a comment of another version the author and the number that it has here.
    fn adopt(&mut self, comment: &mut Comment, people: &[CommentAuthor], known: &[(Said, SmallStr)], is_same: bool) {
        let said = Said::of(comment, people);
        let initials = people.iter().find(|author| author.id == comment.author).map(|author| author.initials.as_str());
        comment.author = self.comment_author(&said.author, initials.unwrap_or_default());
        let here = known.iter().find(|(known, _)| known.is_same_comment(&said)).map(|(_, id)| id.clone());
        comment.id = match here {
            Some(id) => id,
            // A GUID is the same everywhere.
            None if is_same && self.has_threaded_comments() => comment.id.clone(),
            None => self.new_comment_id(&comment.author.clone()),
        };
        if !is_same {
            comment.element = None;
        }
    }

    /// Brings all comments of the document into the threaded form.
    pub fn use_threaded_comments(&mut self) {
        if self.has_threaded_comments() {
            return;
        }
        let all: Vec<Vec<Comment>> = (0..self.slides.len()).map(|slide| self.comments(slide)).collect();
        let mut authors = self.comment_authors();
        let old: Vec<SmallStr> = authors.iter().map(|author| author.id.clone()).collect();
        for author in &mut authors {
            author.id = new_guid((&author.name, &author.id)).as_str().into();
        }
        for (slide, comments) in all.iter().enumerate().filter(|(_, comments)| !comments.is_empty()) {
            self.change_slide(slide, |sheet| {
                let relationships = Arc::make_mut(&mut sheet.relationships);
                relationships.retain(|relationship| &*relationship.rel_type != rel::SLIDE_COMMENTS);
                comments.len()
            });
        }
        let source = Arc::clone(&self.uri);
        Arc::make_mut(&mut self.package)
            .rels_mut(&source)
            .retain(|relationship| &*relationship.rel_type != rel::COMMENT_AUTHORS);
        self.set_comment_authors(&authors, true);
        fn convert(comment: &mut Comment, old: &[SmallStr], authors: &[CommentAuthor]) {
            comment.id = new_guid(&comment.id).as_str().into();
            if let Some(index) = old.iter().position(|id| *id == comment.author) {
                comment.author = authors[index].id.clone();
            }
            comment.element = None;
            comment.replies.iter_mut().for_each(|reply| convert(reply, old, authors));
        }
        for (slide, mut comments) in all.into_iter().enumerate().filter(|(_, comments)| !comments.is_empty()) {
            comments.iter_mut().for_each(|comment| convert(comment, &old, &authors));
            self.set_comments(slide, &comments);
        }
    }
}
