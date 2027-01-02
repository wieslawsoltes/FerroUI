//! The sources that a document cites: books, articles, pages of the web. They are in a custom XML
//! part, with the style in which they are shown.

use crate::cite::CitationStyle;
use crate::{data_parts, Document, Str};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns, SmallStr};

const B: Ns = Ns::B;

named! {
    /// What a source is.
    pub enum SourceKind {
        Book = "Book",
        BookSection = "BookSection",
        JournalArticle = "JournalArticle",
        Article = "ArticleInAPeriodical",
        Proceedings = "ConferenceProceedings",
        Report = "Report",
        SoundRecording = "SoundRecording",
        Performance = "Performance",
        Art = "Art",
        WebDocument = "DocumentFromInternetSite",
        WebSite = "InternetSite",
        Film = "Film",
        Interview = "Interview",
        Patent = "Patent",
        Electronic = "ElectronicSource",
        Case = "Case",
        Other = "Misc",
    }
}

impl SourceKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Book => "Book",
            Self::BookSection => "Book Section",
            Self::JournalArticle => "Journal Article",
            Self::Article => "Article in a Periodical",
            Self::Proceedings => "Conference Proceedings",
            Self::Report => "Report",
            Self::SoundRecording => "Sound Recording",
            Self::Performance => "Performance",
            Self::Art => "Art",
            Self::WebDocument => "Document from Web Site",
            Self::WebSite => "Web Site",
            Self::Film => "Film",
            Self::Interview => "Interview",
            Self::Patent => "Patent",
            Self::Electronic => "Electronic Source",
            Self::Case => "Case",
            Self::Other => "Miscellaneous",
        }
    }

    /// Who made it, by the name of the role in the file.
    pub fn author_role(self) -> &'static str {
        match self {
            Self::SoundRecording => "Composer",
            Self::Performance => "Writer",
            Self::Art => "Artist",
            Self::Film => "Director",
            Self::Interview => "Interviewee",
            Self::Patent => "Inventor",
            Self::Case => "Counsel",
            _ => "Author",
        }
    }

    /// The other roles that people have for it.
    pub fn other_roles(self) -> &'static [&'static str] {
        match self {
            Self::Book => &["Editor", "Translator"],
            Self::BookSection => &["BookAuthor", "Editor", "Translator"],
            Self::JournalArticle | Self::Article | Self::Proceedings => &["Editor"],
            Self::SoundRecording => &["Artist", "Performer", "Conductor", "ProducerName"],
            Self::Performance => &["Performer", "Director", "ProducerName"],
            Self::WebDocument | Self::WebSite => &["Editor", "Translator", "ProducerName"],
            Self::Film => &["Writer", "Performer", "ProducerName"],
            Self::Interview => &["Interviewer", "Editor", "Translator", "Compiler"],
            Self::Patent => &["Editor", "Translator"],
            Self::Electronic => &["Editor", "Translator", "ProducerName"],
            Self::Other => &["Editor", "Translator", "Compiler"],
            Self::Report | Self::Art | Self::Case => &[],
        }
    }

    /// The fields that matter for it, by their names in the file. The others are asked for when
    /// somebody wants to see all.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Book => &["Title", "Year", "City", "Publisher"],
            Self::BookSection => &["Title", "BookTitle", "Year", "Pages", "City", "Publisher"],
            Self::JournalArticle => &["Title", "JournalName", "Year", "Pages"],
            Self::Article => &["Title", "PeriodicalTitle", "Year", "Month", "Day", "Pages"],
            Self::Proceedings => &[
                "Title",
                "Pages",
                "Year",
                "ConferenceName",
                "City",
                "Publisher",
            ],
            Self::Report => &["Title", "Year", "Publisher", "City"],
            Self::SoundRecording => &["Title", "Year", "ProductionCompany", "City"],
            Self::Performance => &["Title", "Year", "Theater", "City"],
            Self::Art => &["Title", "Year", "Institution", "City"],
            Self::WebDocument | Self::WebSite => &[
                "Title",
                "InternetSiteTitle",
                "Year",
                "Month",
                "Day",
                "YearAccessed",
                "MonthAccessed",
                "DayAccessed",
                "URL",
            ],
            Self::Film => &["Title", "Year", "ProductionCompany", "Distributor"],
            Self::Interview => &["Title", "Year", "Month", "Day"],
            Self::Patent => &[
                "Title",
                "Year",
                "Month",
                "Day",
                "CountryRegion",
                "PatentNumber",
            ],
            Self::Electronic => &["Title", "City", "Publisher", "Year", "Medium"],
            Self::Case => &["Title", "CaseNumber", "Court", "Year", "Month", "Day"],
            Self::Other => &["Title", "PublicationTitle", "Year", "City", "Publisher"],
        }
    }

    /// The fields that can be filled in beside [`SourceKind::fields`].
    pub fn more_fields(self) -> Vec<&'static str> {
        let all: &[&str] = match self {
            Self::Book => &[
                "StateProvince",
                "CountryRegion",
                "Volume",
                "NumberVolumes",
                "Edition",
            ],
            Self::BookSection => &["StateProvince", "CountryRegion", "Volume", "Edition"],
            Self::JournalArticle => &["Month", "Day", "City", "Publisher", "Volume", "Issue"],
            Self::Article => &["City", "Publisher", "Edition", "Volume", "Issue"],
            Self::Proceedings => &["StateProvince", "CountryRegion", "Volume"],
            Self::Report => &["Department", "Institution", "ThesisType"],
            Self::SoundRecording => &["AlbumTitle", "RecordingNumber", "CountryRegion"],
            Self::Performance => &["Month", "Day", "StateProvince", "CountryRegion"],
            Self::Art => &[
                "PublicationTitle",
                "Publisher",
                "StateProvince",
                "CountryRegion",
            ],
            Self::WebDocument | Self::WebSite => &["ProductionCompany", "Version"],
            Self::Film => &["CountryRegion", "RecordingNumber"],
            Self::Interview => &["BroadcastTitle", "Broadcaster", "Publisher", "City"],
            Self::Patent => &["Type"],
            Self::Electronic => &["PublicationTitle", "Month", "Day", "Edition", "Version"],
            Self::Case => &["AbbreviatedCaseNumber", "Reporter"],
            Self::Other => &["Month", "Day", "Pages", "Volume", "Issue", "Edition"],
        };
        let common = [
            "ShortTitle",
            "StandardNumber",
            "Pages",
            "Medium",
            "URL",
            "DOI",
            "Comments",
        ];
        let mut more = all.to_vec();
        for name in common {
            if !more.contains(&name) && !self.fields().contains(&name) {
                more.push(name);
            }
        }
        more
    }
}

/// The name of a field in words: `YearAccessed` is "Year accessed".
pub fn source_field_title(name: &str) -> String {
    match name {
        "URL" | "DOI" => return name.to_owned(),
        "InternetSiteTitle" => return "Name of web site".into(),
        "StateProvince" => return "State/Province".into(),
        "CountryRegion" => return "Country/Region".into(),
        "NumberVolumes" => return "Number of volumes".into(),
        "ProducerName" => return "Producer".into(),
        "Type" => return "Type of patent".into(),
        _ => {}
    }
    let mut title = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !title.is_empty() {
            title.push(' ');
            title.extend(letter.to_lowercase());
        } else {
            title.push(letter);
        }
    }
    title
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Person {
    pub last: String,
    pub first: String,
    pub middle: String,
}

/// Those who have a role for a source: people, or an organisation in the place of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Contributors {
    People(Vec<Person>),
    Organisation(String),
}

impl Default for Contributors {
    fn default() -> Self {
        Self::People(Vec::new())
    }
}

impl Contributors {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::People(people) => people.is_empty(),
            Self::Organisation(name) => name.trim().is_empty(),
        }
    }

    /// Reads names as people write them: `Last, First Middle; Last, First`. A name without a comma
    /// has the last name at its end.
    pub fn parse(text: &str) -> Self {
        let people = text
            .split(';')
            .map(str::trim)
            .filter(|name| !name.is_empty());
        Self::People(
            people
                .map(|name| {
                    let (last, rest) = match name.split_once(',') {
                        Some((last, rest)) => (last.trim(), rest.trim()),
                        None => match name.rsplit_once(char::is_whitespace) {
                            Some((rest, last)) => (last, rest.trim()),
                            None => (name, ""),
                        },
                    };
                    let (first, middle) =
                        rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                    Person {
                        last: last.to_owned(),
                        first: first.to_owned(),
                        middle: middle.trim().to_owned(),
                    }
                })
                .collect(),
        )
    }

    /// The names as [`Contributors::parse`] reads them, or the one of the organisation.
    pub fn to_text(&self) -> String {
        match self {
            Self::Organisation(name) => name.clone(),
            Self::People(people) => {
                let names: Vec<String> = people
                    .iter()
                    .map(|person| {
                        let first = format!("{} {}", person.first, person.middle);
                        match first.trim() {
                            "" => person.last.clone(),
                            first => format!("{}, {first}", person.last),
                        }
                    })
                    .collect();
                names.join("; ")
            }
        }
    }
}

/// A source. The element has all that is known about it, also what nothing here asks for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CitedSource {
    element: Element,
}

impl CitedSource {
    pub fn new(kind: SourceKind, tag: &str) -> Self {
        let mut source = Self {
            element: Element::new(B, "Source"),
        };
        source.set("Tag", tag);
        source.set("SourceType", kind.name());
        source.set("Guid", &data_parts::id_of(&format!("{}{tag}", kind.name())));
        source
    }

    /// The name that citations use.
    pub fn tag(&self) -> &str {
        self.get("Tag").unwrap_or_default()
    }

    pub fn kind(&self) -> SourceKind {
        self.get("SourceType")
            .and_then(SourceKind::parse)
            .unwrap_or(SourceKind::Other)
    }

    pub fn set_kind(&mut self, kind: SourceKind) {
        self.set("SourceType", kind.name());
    }

    /// The text of a field by its name in the file. An empty one counts as none.
    pub fn get(&self, field: &str) -> Option<&str> {
        let text = self.element.child(B, field)?.children.first()?;
        match text {
            Node::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
            Node::Element(_) => None,
        }
    }

    /// Changes a field; an empty text takes it away.
    pub fn set(&mut self, field: &str, text: &str) {
        let text = text.trim();
        let new =
            (!text.is_empty()).then(|| Element::new(B, field).with_text(SmallStr::from(text)));
        replace(&mut self.element, field, new);
    }

    /// Those with a role.
    pub fn contributors(&self, role: &str) -> Contributors {
        let found = self
            .element
            .child(B, "Author")
            .and_then(|roles| roles.child(B, role));
        let Some(own) = found else {
            return Contributors::default();
        };
        if let Some(name) = own.child(B, "Corporate") {
            return Contributors::Organisation(name.text().trim().to_owned());
        }
        let Some(list) = own.child(B, "NameList") else {
            return Contributors::default();
        };
        let part = |person: &Element, name: &str| {
            person
                .child(B, name)
                .map(|part| part.text().trim().to_owned())
                .unwrap_or_default()
        };
        let people = list.elements().filter(|person| person.is(B, "Person"));
        Contributors::People(
            people
                .map(|person| Person {
                    last: part(person, "Last"),
                    first: part(person, "First"),
                    middle: part(person, "Middle"),
                })
                .filter(|person| *person != Person::default())
                .collect(),
        )
    }

    pub fn set_contributors(&mut self, role: &str, names: &Contributors) {
        let new = match names {
            _ if names.is_empty() => None,
            Contributors::Organisation(name) => {
                Some(Element::new(B, "Corporate").with_text(SmallStr::from(name.trim())))
            }
            Contributors::People(people) => {
                let people = people.iter().map(|person| {
                    let parts = [
                        ("Last", &person.last),
                        ("Middle", &person.middle),
                        ("First", &person.first),
                    ];
                    let parts = parts.into_iter().filter(|(_, text)| !text.is_empty());
                    Element::new(B, "Person").with_children(
                        parts.map(|(name, text)| Element::new(B, name).with_text(text.as_str())),
                    )
                });
                Some(Element::new(B, "NameList").with_children(people))
            }
        };
        let mut roles = self
            .element
            .child(B, "Author")
            .cloned()
            .unwrap_or_else(|| Element::new(B, "Author"));
        replace(
            &mut roles,
            role,
            new.map(|names| Element::new(B, role).with_child(names)),
        );
        let roles = (!roles.children.is_empty()).then_some(roles);
        replace(&mut self.element, "Author", roles);
    }

    /// Those who made it: with the role of its kind, or else with another one.
    pub fn creators(&self) -> Contributors {
        let kind = self.kind();
        let others: &[&str] = match kind {
            SourceKind::SoundRecording => &["Artist", "Performer", "Author"],
            SourceKind::Performance => &["Author", "Director", "Performer"],
            SourceKind::Film => &["Writer", "ProducerName", "Author"],
            _ => &["Author"],
        };
        std::iter::once(kind.author_role())
            .chain(others.iter().copied())
            .map(|role| self.contributors(role))
            .find(|names| !names.is_empty())
            .unwrap_or_default()
    }

    pub fn title(&self) -> Option<&str> {
        let names = [
            "Title",
            "BookTitle",
            "PublicationTitle",
            "InternetSiteTitle",
            "AlbumTitle",
            "BroadcastTitle",
            "ShortTitle",
            "CaseNumber",
            "PatentNumber",
        ];
        names.into_iter().find_map(|name| self.get(name))
    }

    /// The source in one line, for lists.
    pub fn summary(&self) -> String {
        let parts = [
            Some(self.creators().to_text()).filter(|names| !names.is_empty()),
            self.title().map(str::to_owned),
            self.get("Year").map(|year| format!("({year})")),
        ];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        if parts.is_empty() {
            return self.tag().to_owned();
        }
        parts.join("; ").replace("; (", " (")
    }
}

/// Puts a child element in the place of those with its name, or takes them away.
fn replace(parent: &mut Element, local: &str, new: Option<Element>) {
    let is_it = |node: &Node| matches!(node, Node::Element(element) if element.is(B, local));
    let at = parent.children.iter().position(is_it);
    parent.children.retain(|node| !is_it(node));
    if let Some(new) = new {
        let at = at
            .unwrap_or(parent.children.len())
            .min(parent.children.len());
        parent.children.insert(at, Node::Element(new));
    }
}

/// The sources of a document and how they are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Absent when the document has a style that is not known here.
    pub style: Option<CitationStyle>,
    pub list: Vec<CitedSource>,
    /// The attributes of the list as they were read.
    root: Option<Element>,
}

impl Sources {
    pub fn get(&self, tag: &str) -> Option<&CitedSource> {
        self.list.iter().find(|source| source.tag() == tag)
    }

    /// A tag for a source that no other one has, made of the name and the year as `Doe08`.
    pub fn free_tag(&self, source: &CitedSource) -> String {
        let name = match source.creators() {
            Contributors::Organisation(name) => name,
            Contributors::People(people) => match people.into_iter().next() {
                Some(person) => person.last,
                None => source.title().unwrap_or("Source").to_owned(),
            },
        };
        let mut stem: String = name
            .chars()
            .filter(|char| char.is_alphanumeric())
            .take(3)
            .collect();
        let year: Vec<char> = source.get("Year").unwrap_or_default().chars().collect();
        stem.extend(&year[year.len().saturating_sub(2)..]);
        if stem.is_empty() {
            stem.push_str("Source");
        }
        if self.get(&stem).is_none() {
            return stem;
        }
        let mut tags = (1..).map(|number| format!("{stem}{number}"));
        tags.find(|tag| self.get(tag).is_none()).unwrap_or(stem)
    }

    /// Adds a source or puts it in the place of the one with its tag.
    pub fn put(&mut self, source: CitedSource) {
        match self.list.iter_mut().find(|own| own.tag() == source.tag()) {
            Some(own) => *own = source,
            None => self.list.push(source),
        }
    }
}

impl Document {
    pub fn sources(&self) -> Sources {
        let Some(part) = self.data_part(B, "Sources") else {
            return Sources {
                style: Some(CitationStyle::default()),
                ..Sources::default()
            };
        };
        let root = &part.element;
        let sources = root.elements().filter(|source| source.is(B, "Source"));
        Sources {
            style: match root.attr("StyleName").filter(|name| !name.is_empty()) {
                Some(name) => CitationStyle::of_name(name),
                None => Some(CitationStyle::default()),
            },
            list: sources
                .map(|element| CitedSource {
                    element: element.clone(),
                })
                .collect(),
            root: Some(Element {
                children: Vec::new(),
                ..(**root).clone()
            }),
        }
    }

    pub fn set_sources(&mut self, sources: &Sources) {
        let mut root = sources
            .root
            .clone()
            .unwrap_or_else(|| Element::new(B, "Sources"));
        if let Some(style) = sources.style {
            let (file, name, version) = style.names();
            for (local, value) in [
                ("SelectedStyle", file),
                ("StyleName", name),
                ("Version", version),
            ] {
                root.set_attr(Ns::NONE, local, Str::from(value));
            }
        }
        root.children.clear();
        for source in &sources.list {
            root.push(source.element.clone());
        }
        self.set_data_part(root);
    }
}
