//! How citations and bibliographies are written in the styles of the style guides.

use crate::{CitedSource, Contributors, FieldCode, Person, SourceKind, Sources};

/// A style of citations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CitationStyle {
    #[default]
    Apa,
    Chicago,
    Harvard,
    Ieee,
    Iso690,
    Iso690Numbers,
    Mla,
    Turabian,
}

impl CitationStyle {
    pub const ALL: &'static [Self] = &[
        Self::Apa,
        Self::Chicago,
        Self::Harvard,
        Self::Ieee,
        Self::Iso690,
        Self::Iso690Numbers,
        Self::Mla,
        Self::Turabian,
    ];

    /// The file, the name and the version that documents have for the style.
    pub(crate) fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Apa => ("\\APASixthEditionOfficeOnline.xsl", "APA", "6"),
            Self::Chicago => ("\\CHICAGO.XSL", "Chicago", "16"),
            Self::Harvard => (
                "\\HarvardAnglia2008OfficeOnline.xsl",
                "Harvard - Anglia",
                "2008",
            ),
            Self::Ieee => ("\\IEEE2006OfficeOnline.xsl", "IEEE", "2006"),
            Self::Iso690 => ("\\ISO690.XSL", "ISO 690 - First Element and Date", "1987"),
            Self::Iso690Numbers => (
                "\\ISO690Nmerical.XSL",
                "ISO 690 - Numerical Reference",
                "1987",
            ),
            Self::Mla => ("\\MLASeventhEditionOfficeOnline.xsl", "MLA", "7"),
            Self::Turabian => ("\\TURABIAN.XSL", "Turabian", "6"),
        }
    }

    pub fn name(self) -> &'static str {
        self.names().1
    }

    pub(crate) fn of_name(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let starts = [
            ("apa", Self::Apa),
            ("chicago", Self::Chicago),
            ("harvard", Self::Harvard),
            ("ieee", Self::Ieee),
            ("iso 690 - num", Self::Iso690Numbers),
            ("iso 690", Self::Iso690),
            ("mla", Self::Mla),
            ("turabian", Self::Turabian),
        ];
        let found = starts.iter().find(|(start, _)| name.starts_with(start));
        found.map(|(_, style)| *style)
    }

    /// Whether sources have numbers in the order in which they are cited.
    pub fn is_numbered(self) -> bool {
        matches!(self, Self::Ieee | Self::Iso690Numbers)
    }
}

/// One source of a citation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CitedItem {
    pub tag: String,
    pub pages: Option<String>,
    pub volume: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub no_author: bool,
    pub no_year: bool,
    pub no_title: bool,
}

/// What a `CITATION` field says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Citation {
    pub items: Vec<CitedItem>,
    language: Option<String>,
}

impl Citation {
    pub fn new(tag: &str) -> Self {
        Self {
            items: vec![CitedItem {
                tag: tag.to_owned(),
                ..CitedItem::default()
            }],
            language: None,
        }
    }

    pub fn parse(code: &FieldCode) -> Option<Self> {
        let tag = code.argument(0).filter(|_| code.name == "CITATION")?;
        let mut citation = Self::new(tag);
        for (switch, text) in &code.switches {
            let text = text.clone();
            if switch == "l" {
                citation.language = text;
                continue;
            }
            if switch == "m" {
                citation.items.push(CitedItem {
                    tag: text.unwrap_or_default(),
                    ..CitedItem::default()
                });
                continue;
            }
            let Some(item) = citation.items.last_mut() else {
                continue;
            };
            match &**switch {
                "p" => item.pages = text,
                "v" => item.volume = text,
                "f" => item.prefix = text,
                "s" => item.suffix = text,
                "n" => item.no_author = true,
                "y" => item.no_year = true,
                "t" => item.no_title = true,
                _ => {}
            }
        }
        Some(citation)
    }

    /// The code of the field.
    pub fn to_code(&self) -> String {
        let quoted = |text: &str| {
            if text.is_empty() || text.contains([' ', '"', '\\']) {
                format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                text.to_owned()
            }
        };
        let mut code = String::from("CITATION");
        for (index, item) in self.items.iter().enumerate() {
            if index > 0 {
                code.push_str(" \\m");
            }
            code.push_str(&format!(" {}", quoted(&item.tag)));
            let texts = [
                ("f", &item.prefix),
                ("s", &item.suffix),
                ("p", &item.pages),
                ("v", &item.volume),
            ];
            for (switch, text) in texts {
                if let Some(text) = text.as_deref().filter(|text| !text.trim().is_empty()) {
                    code.push_str(&format!(" \\{switch} {}", quoted(text)));
                }
            }
            let flags = [
                ("n", item.no_author),
                ("y", item.no_year),
                ("t", item.no_title),
            ];
            for (switch, _) in flags.iter().filter(|(_, on)| *on) {
                code.push_str(&format!(" \\{switch}"));
            }
            if index == 0 {
                let language = self.language.as_deref().unwrap_or("1033");
                code.push_str(&format!(" \\l {language}"));
            }
        }
        code
    }
}

/// Text with the same look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// A line that is put together from pieces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub pieces: Vec<Piece>,
}

impl Line {
    fn push(&mut self, text: &str, bold: bool, italic: bool) -> &mut Self {
        if text.is_empty() {
            return self;
        }
        match self.pieces.last_mut() {
            Some(last) if (last.bold, last.italic) == (bold, italic) => last.text.push_str(text),
            _ => self.pieces.push(Piece {
                text: text.to_owned(),
                bold,
                italic,
            }),
        }
        self
    }

    fn add(&mut self, text: &str) -> &mut Self {
        self.push(text, false, false)
    }

    fn italic(&mut self, text: &str) -> &mut Self {
        self.push(text, false, true)
    }

    fn bold(&mut self, text: &str) -> &mut Self {
        self.push(text, true, false)
    }

    /// A text with something before it, or nothing when there is none.
    fn with(&mut self, before: &str, text: Option<&str>) -> &mut Self {
        if let Some(text) = text {
            self.gap(before).add(text);
        }
        self
    }

    /// What stands between two parts. It is left out at the start of the line.
    fn gap(&mut self, text: &str) -> &mut Self {
        if self.pieces.is_empty() {
            return self;
        }
        self.add(text)
    }

    fn ends_sentence(&self) -> bool {
        self.pieces
            .last()
            .is_some_and(|last| last.text.trim_end().ends_with(['.', '?', '!']))
    }

    fn stop(&mut self) -> &mut Self {
        if !self.pieces.is_empty() && !self.ends_sentence() {
            let italic = self.pieces.last().is_some_and(|last| last.italic);
            self.push(".", false, italic);
        }
        self
    }

    pub fn text(&self) -> String {
        self.pieces.iter().map(|piece| &*piece.text).collect()
    }
}

fn initials(person: &Person) -> String {
    let mut short = String::new();
    for name in [&person.first, &person.middle] {
        for word in name.split_whitespace() {
            if !short.is_empty() {
                short.push(' ');
            }
            for (index, part) in word.split('-').enumerate() {
                let Some(letter) = part.chars().next() else {
                    continue;
                };
                if index > 0 {
                    short.push('-');
                }
                short.push(letter);
                short.push('.');
            }
        }
    }
    short
}

/// The forms of a name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `Doe, J. M.`
    LastInitials,
    /// `J. M. Doe`
    InitialsLast,
    /// `Doe, John M.`
    LastFirst,
    /// `John M. Doe`
    FirstLast,
}

fn name(person: &Person, form: Form) -> String {
    let first = match form {
        Form::LastInitials | Form::InitialsLast => initials(person),
        Form::LastFirst | Form::FirstLast => format!("{} {}", person.first, person.middle),
    };
    let first = first.trim();
    if first.is_empty() {
        return person.last.clone();
    }
    match form {
        Form::LastInitials | Form::LastFirst => format!("{}, {first}", person.last),
        Form::InitialsLast | Form::FirstLast => format!("{first} {}", person.last),
    }
}

/// How several names are put together.
struct Names {
    first: Form,
    others: Form,
    /// Before the last one of two, and of more.
    last: [&'static str; 2],
    /// More names than this are cut to the first one.
    most: usize,
}

impl Names {
    fn text(&self, names: &Contributors) -> Option<String> {
        let people = match names {
            Contributors::Organisation(name) => return Some(name.trim().to_owned()),
            Contributors::People(people) => people,
        };
        let first = name(people.first()?, self.first);
        if people.len() > self.most {
            return Some(format!("{first}, et al."));
        }
        let mut text = first;
        let end = people.len() - 1;
        for (index, person) in people.iter().enumerate().skip(1) {
            let between = match index {
                1 if end == 1 => self.last[0],
                _ if index == end => self.last[1],
                _ => ", ",
            };
            text.push_str(between);
            text.push_str(&name(person, self.others));
        }
        Some(text)
    }
}

/// The names in the text of a citation.
fn last_names(names: &Contributors, last: [&str; 2], most: usize) -> Option<String> {
    let people = match names {
        Contributors::Organisation(name) => return Some(name.trim().to_owned()),
        Contributors::People(people) => people,
    };
    let first = &people.first()?.last;
    Some(match people.len() {
        1 => first.clone(),
        count if count > most => format!("{first} et al."),
        2 => format!("{first}{}{}", last[0], people[1].last),
        count => {
            let middle: Vec<&str> = people[..count - 1]
                .iter()
                .map(|person| &*person.last)
                .collect();
            format!("{}{}{}", middle.join(", "), last[1], people[count - 1].last)
        }
    })
}

/// The groups of kinds that are written alike.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// A work that stands for itself.
    Whole,
    /// A part of a book.
    Part,
    /// A part of something that comes again and again.
    Article,
    Web,
}

fn shape(source: &CitedSource) -> Shape {
    match source.kind() {
        SourceKind::BookSection => Shape::Part,
        SourceKind::JournalArticle | SourceKind::Article | SourceKind::Proceedings => {
            Shape::Article
        }
        SourceKind::WebDocument | SourceKind::WebSite => Shape::Web,
        SourceKind::Electronic if source.get("URL").is_some() => Shape::Web,
        _ => Shape::Whole,
    }
}

/// What the styles ask about a source.
struct Facts<'s> {
    source: &'s CitedSource,
    creators: Contributors,
    editors: Contributors,
    shape: Shape,
    title: &'s str,
    /// The book, the journal or the site that it is in.
    within: Option<&'s str>,
    /// City and publisher, or who else made it known.
    place: Option<String>,
    maker: Option<&'s str>,
    year: Option<&'s str>,
    month: Option<&'s str>,
    day: Option<&'s str>,
    pages: Option<&'s str>,
    volume: Option<&'s str>,
    issue: Option<&'s str>,
    edition: Option<String>,
    url: Option<&'s str>,
    /// The day, the month and the year somebody looked at it.
    seen: [Option<&'s str>; 3],
}

/// `2` is `2nd`; words stay as they are.
fn ordinal(text: &str) -> String {
    let Ok(number) = text.parse::<u32>() else {
        return text.to_owned();
    };
    let end = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{end}")
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A month that was written as a number has its name.
fn month(text: &str) -> &str {
    let number = text.parse::<usize>().ok();
    number
        .and_then(|number| MONTHS.get(number.checked_sub(1)?).copied())
        .unwrap_or(text)
}

impl<'s> Facts<'s> {
    fn of(source: &'s CitedSource) -> Self {
        let any = |names: &[&str]| names.iter().find_map(|name| source.get(name));
        let title = source.title().unwrap_or_default();
        let within = match source.kind() {
            SourceKind::BookSection => any(&["BookTitle"]),
            SourceKind::JournalArticle => any(&["JournalName", "PublicationTitle"]),
            SourceKind::Article => any(&["PeriodicalTitle", "PublicationTitle"]),
            SourceKind::Proceedings => any(&["ConferenceName", "PublicationTitle"]),
            SourceKind::WebDocument | SourceKind::WebSite => any(&["InternetSiteTitle"]),
            SourceKind::SoundRecording => any(&["AlbumTitle"]),
            SourceKind::Interview => any(&["BroadcastTitle", "PublicationTitle"]),
            _ => any(&["PublicationTitle"]),
        };
        let maker = any(&[
            "Publisher",
            "Institution",
            "Distributor",
            "ProductionCompany",
            "Broadcaster",
            "Theater",
            "Court",
        ]);
        let place: Vec<&str> = ["City", "StateProvince", "CountryRegion"]
            .iter()
            .filter_map(|name| source.get(name))
            .collect();
        Self {
            source,
            creators: source.creators(),
            editors: source.contributors("Editor"),
            shape: shape(source),
            title,
            within: within.filter(|within| *within != title),
            place: (!place.is_empty()).then(|| place.join(", ")),
            maker,
            year: source.get("Year"),
            month: source.get("Month").map(month),
            day: source.get("Day"),
            pages: source.get("Pages"),
            volume: source.get("Volume"),
            issue: source.get("Issue"),
            edition: source.get("Edition").map(ordinal),
            url: source.get("URL"),
            seen: [
                source.get("DayAccessed"),
                source.get("MonthAccessed").map(month),
                source.get("YearAccessed"),
            ],
        }
    }

    /// `City: Publisher`, with the sign between them.
    fn made(&self, between: &str) -> Option<String> {
        match (&self.place, self.maker) {
            (Some(place), Some(maker)) => Some(format!("{place}{between}{maker}")),
            (Some(place), None) => Some(place.clone()),
            (None, Some(maker)) => Some(maker.to_owned()),
            (None, None) => None,
        }
    }

    /// `3 May 2008`
    fn day_first(parts: [Option<&str>; 3]) -> Option<String> {
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// `May 3, 2008`
    fn month_first([day, month, year]: [Option<&str>; 3]) -> Option<String> {
        let start: Vec<&str> = [month, day].into_iter().flatten().collect();
        match (start.join(" "), year) {
            (start, None) if start.is_empty() => None,
            (start, None) => Some(start),
            (start, Some(year)) if start.is_empty() => Some(year.to_owned()),
            (start, Some(year)) => Some(format!("{start}, {year}")),
        }
    }

    /// `p. 12` or `pp. 12-14`.
    fn numbered_pages(&self) -> Option<String> {
        self.pages.map(pages)
    }
}

fn pages(text: &str) -> String {
    let several = text.contains(['-', '\u{2013}', ',', ';', ' ']);
    format!("{} {text}", if several { "pp." } else { "p." })
}

fn apa(facts: &Facts<'_>) -> Line {
    let names = |first| Names {
        first,
        others: first,
        last: [", & ", ", & "],
        most: 7,
    };
    let mut line = Line::default();
    let date = {
        let rest = if facts.shape == Shape::Whole || facts.shape == Shape::Part {
            None
        } else {
            Facts::day_first([facts.month, facts.day, None])
        };
        match (facts.year, rest) {
            (Some(year), Some(rest)) => format!("({year}, {rest})"),
            (Some(year), None) => format!("({year})"),
            (None, _) => "(n.d.)".to_owned(),
        }
    };
    let mut authors = names(Form::LastInitials).text(&facts.creators);
    if authors.is_none() && facts.shape == Shape::Whole {
        let editors = names(Form::LastInitials).text(&facts.editors);
        authors = editors.map(|editors| match &facts.editors {
            Contributors::People(people) if people.len() > 1 => format!("{editors} (Eds.)"),
            _ => format!("{editors} (Ed.)"),
        });
    }
    let is_own = matches!(facts.shape, Shape::Whole | Shape::Web);
    let title = |line: &mut Line| {
        if is_own {
            line.italic(facts.title);
        } else {
            line.add(facts.title);
        }
        let more = [
            facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed.")),
            facts
                .volume
                .filter(|_| facts.shape == Shape::Whole)
                .map(|volume| format!("Vol. {volume}")),
        ];
        let more: Vec<String> = more.into_iter().flatten().collect();
        if !more.is_empty() {
            line.add(&format!(" ({})", more.join(", ")));
        }
        line.stop();
    };
    match authors {
        Some(authors) => {
            line.add(&authors).stop().add(" ").add(&date).stop();
            if !facts.title.is_empty() {
                line.add(" ");
                title(&mut line);
            }
        }
        None => {
            title(&mut line);
            line.gap(" ").add(&date).stop();
        }
    }
    match facts.shape {
        Shape::Article => {
            if let Some(within) = facts.within {
                line.add(" ").italic(within);
            }
            if let Some(volume) = facts.volume {
                line.italic(", ").italic(volume);
            }
            if let Some(issue) = facts.issue {
                line.add(&format!("({issue})"));
            }
            let pages = match facts.source.kind() {
                SourceKind::JournalArticle => facts.pages.map(str::to_owned),
                _ => facts.numbered_pages(),
            };
            line.with(", ", pages.as_deref()).stop();
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Part => {
            line.add(" In ");
            if let Some(editors) = names(Form::InitialsLast).text(&facts.editors) {
                line.add(&editors).add(", ");
            }
            line.italic(facts.within.unwrap_or("Collection"));
            let pages = facts.numbered_pages();
            line.with(" (", pages.map(|pages| format!("{pages})")).as_deref());
            line.stop().with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Whole => {
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Web => {
            if let Some(url) = facts.url {
                line.add(" Retrieved ");
                if let Some(seen) = Facts::month_first(facts.seen) {
                    line.add(&seen).add(", ");
                }
                line.add("from ");
                if let Some(within) = facts.within {
                    line.add(within).add(": ");
                }
                line.add(url);
            } else if let Some(within) = facts.within {
                line.add(" ").add(within).stop();
            }
        }
    }
    line
}

fn mla(facts: &Facts<'_>) -> Line {
    let names = |first| Names {
        first,
        others: Form::FirstLast,
        last: [" and ", " and "],
        most: 3,
    };
    let mut line = Line::default();
    if let Some(authors) = names(Form::LastFirst).text(&facts.creators) {
        line.add(&authors).stop().add(" ");
    }
    let editors = names(Form::FirstLast).text(&facts.editors);
    let medium = facts.source.get("Medium");
    match facts.shape {
        Shape::Whole => {
            line.italic(facts.title).stop();
            line.with(" ", editors.map(|names| format!("Ed. {names}")).as_deref());
            line.stop();
            let edition = facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed."));
            line.with(" ", edition.as_deref());
            line.with(
                " ",
                facts
                    .volume
                    .map(|volume| format!("Vol. {volume}."))
                    .as_deref(),
            );
            let made = facts.made(": ");
            line.with(" ", made.as_deref());
            let before = if made.is_some() { ", " } else { " " };
            line.with(before, facts.year).stop();
            line.with(" ", Some(medium.unwrap_or("Print"))).stop();
        }
        Shape::Part => {
            line.add(&format!("\"{}\"", stopped(facts.title)));
            line.add(" ")
                .italic(facts.within.unwrap_or("Collection"))
                .stop();
            line.with(" ", editors.map(|names| format!("Ed. {names}")).as_deref());
            line.stop();
            let made = facts.made(": ");
            line.with(" ", made.as_deref());
            let before = if made.is_some() { ", " } else { " " };
            line.with(before, facts.year).stop();
            line.with(" ", facts.pages).stop();
            line.with(" ", Some(medium.unwrap_or("Print"))).stop();
        }
        Shape::Article => {
            line.add(&format!("\"{}\"", stopped(facts.title)));
            if let Some(within) = facts.within {
                line.add(" ").italic(within);
            }
            let number = match (facts.volume, facts.issue) {
                (Some(volume), Some(issue)) => Some(format!("{volume}.{issue}")),
                (volume, issue) => volume.or(issue).map(str::to_owned),
            };
            line.with(" ", number.as_deref());
            let date = match number {
                Some(_) => facts.year.map(|year| format!("({year})")),
                None => Facts::day_first([facts.day, facts.month, facts.year]),
            };
            line.with(" ", date.as_deref());
            line.with(": ", facts.pages).stop();
            line.with(" ", Some(medium.unwrap_or("Print"))).stop();
        }
        Shape::Web => {
            line.italic(facts.title).stop();
            line.with(" ", facts.within).stop();
            line.with(" ", facts.maker).stop();
            let date = Facts::day_first([facts.day, facts.month, facts.year]);
            line.with(" ", Some(date.as_deref().unwrap_or("n.d.")))
                .stop();
            line.with(" ", Some(medium.unwrap_or("Web"))).stop();
            let seen = Facts::day_first(facts.seen);
            line.with(" ", seen.as_deref()).stop();
            line.with(" ", facts.url.map(|url| format!("<{url}>.")).as_deref());
        }
    }
    line
}

/// A title with the stop that goes inside the quotation marks.
fn stopped(text: &str) -> String {
    if text.ends_with(['.', '?', '!']) {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

fn chicago(facts: &Facts<'_>) -> Line {
    let names = |first| Names {
        first,
        others: Form::FirstLast,
        last: [", and ", ", and "],
        most: 10,
    };
    let mut line = Line::default();
    let mut authors = names(Form::LastFirst).text(&facts.creators);
    let editors = names(Form::FirstLast).text(&facts.editors);
    let is_edited = authors.is_none() && facts.shape == Shape::Whole;
    if is_edited {
        let first = names(Form::LastFirst).text(&facts.editors);
        authors = first.map(|names| match &facts.editors {
            Contributors::People(people) if people.len() > 1 => format!("{names}, eds"),
            _ => format!("{names}, ed"),
        });
    }
    let year = facts.year.unwrap_or("n.d.");
    let is_own = matches!(facts.shape, Shape::Whole | Shape::Web);
    let title = |line: &mut Line| {
        if is_own {
            line.italic(facts.title).stop();
        } else {
            line.add(&format!("\"{}\"", stopped(facts.title)));
        }
    };
    if let Some(authors) = &authors {
        line.add(authors).stop().add(" ").add(year).stop().add(" ");
        title(&mut line);
    } else {
        title(&mut line);
        line.add(" ").add(year).stop();
    }
    match facts.shape {
        Shape::Whole => {
            if !is_edited {
                let editors = editors.map(|names| format!("Edited by {names}"));
                line.with(" ", editors.as_deref()).stop();
            }
            let edition = facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed."));
            line.with(" ", edition.as_deref());
            line.with(
                " ",
                facts
                    .volume
                    .map(|volume| format!("Vol. {volume}."))
                    .as_deref(),
            );
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Part => {
            line.add(" In ")
                .italic(facts.within.unwrap_or("Collection"));
            line.with(
                ", ",
                editors.map(|names| format!("edited by {names}")).as_deref(),
            );
            line.with(", ", facts.pages).stop();
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Article => {
            if let Some(within) = facts.within {
                line.add(" ").italic(within);
            }
            line.with(" ", facts.volume);
            line.with(
                " ",
                facts.issue.map(|issue| format!("({issue})")).as_deref(),
            );
            if facts.volume.is_none() {
                let date = Facts::month_first([facts.day, facts.month, None]);
                line.with(", ", date.as_deref());
            }
            line.with(": ", facts.pages).stop();
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Web => {
            line.with(" ", facts.within).stop();
            let date = Facts::month_first([facts.day, facts.month, None]);
            line.with(" ", date.as_deref()).stop();
            let seen = Facts::month_first(facts.seen).map(|seen| format!("Accessed {seen}"));
            line.with(" ", seen.as_deref()).stop();
            line.with(" ", facts.url).stop();
        }
    }
    line
}

fn harvard(facts: &Facts<'_>) -> Line {
    let names = Names {
        first: Form::LastInitials,
        others: Form::LastInitials,
        last: [" & ", " & "],
        most: 10,
    };
    let mut line = Line::default();
    let year = facts.year.unwrap_or("n.d.");
    let own = names.text(&facts.creators).or_else(|| {
        let editors = names.text(&facts.editors)?;
        Some(format!("{editors} ed."))
    });
    match own {
        Some(authors) => line.add(&authors).add(", "),
        None => line.add(facts.maker.unwrap_or("Anon.")).add(", "),
    };
    line.add(year).stop().add(" ");
    match facts.shape {
        Shape::Whole => {
            line.italic(facts.title).stop();
            let edition = facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed."));
            line.with(" ", edition.as_deref());
            line.with(" ", facts.made(": ").as_deref()).stop();
        }
        Shape::Part => {
            line.add(facts.title).stop().add(" In: ");
            if let Some(editors) = names.text(&facts.editors) {
                let word = match &facts.editors {
                    Contributors::People(people) if people.len() > 1 => "eds.",
                    _ => "ed.",
                };
                line.add(&format!("{editors}, {word} "));
            }
            line.italic(facts.within.unwrap_or("Collection")).stop();
            line.with(" ", facts.made(": ").as_deref());
            line.with(", ", facts.numbered_pages().as_deref()).stop();
        }
        Shape::Article => {
            line.add(facts.title).stop();
            if let Some(within) = facts.within {
                line.add(" ").italic(within);
            }
            let date = Facts::day_first([facts.day, facts.month, None]);
            line.with(", ", date.as_deref());
            let number = match (facts.volume, facts.issue) {
                (Some(volume), Some(issue)) => Some(format!("{volume}({issue})")),
                (volume, None) => volume.map(str::to_owned),
                (None, Some(issue)) => Some(format!("Issue {issue}")),
            };
            line.with(", ", number.as_deref());
            line.with(", ", facts.numbered_pages().as_deref()).stop();
        }
        Shape::Web => {
            line.italic(facts.title).stop().add(" [Online]");
            if let Some(url) = facts.url {
                line.add(" Available at: ").add(url);
            }
            if let Some(seen) = Facts::day_first(facts.seen) {
                line.add(&format!(" [Accessed {seen}]"));
            }
            line.stop();
        }
    }
    line
}

fn ieee(facts: &Facts<'_>) -> Line {
    let names = Names {
        first: Form::InitialsLast,
        others: Form::InitialsLast,
        last: [" and ", " and "],
        most: 6,
    };
    let mut line = Line::default();
    line.with("", names.text(&facts.creators).as_deref());
    match facts.shape {
        Shape::Whole => {
            line.gap(", ").italic(facts.title);
            let edition = facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed."));
            line.with(", ", edition.as_deref());
            line.with(
                ", ",
                facts
                    .volume
                    .map(|volume| format!("vol. {volume}"))
                    .as_deref(),
            );
            line.with(", ", facts.made(": ").as_deref());
            line.with(", ", facts.year).stop();
        }
        Shape::Part => {
            line.gap(", ").add(&format!("\"{},\"", facts.title));
            line.add(" in ")
                .italic(facts.within.unwrap_or("Collection"));
            line.with(", ", facts.made(": ").as_deref());
            line.with(", ", facts.year);
            line.with(", ", facts.numbered_pages().as_deref()).stop();
        }
        Shape::Article => {
            line.gap(", ").add(&format!("\"{},\"", facts.title));
            if let Some(within) = facts.within {
                let before = if facts.source.kind() == SourceKind::Proceedings {
                    " in "
                } else {
                    " "
                };
                line.add(before).italic(within);
            }
            line.with(
                ", ",
                facts
                    .volume
                    .map(|volume| format!("vol. {volume}"))
                    .as_deref(),
            );
            line.with(
                ", ",
                facts.issue.map(|issue| format!("no. {issue}")).as_deref(),
            );
            line.with(", ", facts.numbered_pages().as_deref());
            line.with(", ", facts.place.as_deref());
            let date = Facts::day_first([facts.day, facts.month, facts.year]);
            line.with(", ", date.as_deref()).stop();
        }
        Shape::Web => {
            line.gap(", ").add(&format!("\"{},\"", facts.title));
            line.with(" ", facts.maker.or(facts.within));
            let date = Facts::day_first([facts.day, facts.month, facts.year]);
            line.with(", ", date.as_deref()).stop().add(" [Online].");
            if let Some(url) = facts.url {
                line.add(" Available: ").add(url).stop();
            }
            if let Some(seen) = Facts::day_first(facts.seen) {
                line.add(&format!(" [Accessed {seen}]."));
            }
        }
    }
    line
}

fn iso690(facts: &Facts<'_>, numbers: bool) -> Line {
    let names = Names {
        first: Form::LastFirst,
        others: Form::LastFirst,
        last: [" and ", " and "],
        most: 3,
    };
    let mut line = Line::default();
    if let Some(authors) = names.text(&facts.creators) {
        line.bold(&stopped(&authors)).add(" ");
    }
    if !numbers {
        let year = facts.year.unwrap_or("n.d.");
        line.add(year).stop().add(" ");
    }
    let end = |line: &mut Line| {
        line.with(" ", facts.made(" : ").as_deref());
        line.with(", ", facts.year).stop();
    };
    match facts.shape {
        Shape::Whole => {
            line.italic(facts.title).stop();
            let edition = facts
                .edition
                .as_ref()
                .map(|edition| format!("{edition} ed."));
            line.with(" ", edition.as_deref());
            end(&mut line);
            line.with(
                " ",
                facts
                    .volume
                    .map(|volume| format!("Vol. {volume}"))
                    .as_deref(),
            );
            line.stop();
        }
        Shape::Part => {
            line.add(facts.title).stop();
            if let Some(editors) = names.text(&facts.editors) {
                line.add(&format!(" [ed.] {editors}")).stop();
            }
            line.add(" ")
                .italic(facts.within.unwrap_or("Collection"))
                .stop();
            end(&mut line);
            line.with(" ", facts.numbered_pages().as_deref()).stop();
        }
        Shape::Article => {
            line.add(facts.title).stop();
            line.with(" ", facts.made(" : ").as_deref());
            if facts.maker.is_some() || facts.place.is_some() {
                line.with(
                    ", ",
                    Facts::day_first([facts.day, facts.month, facts.year]).as_deref(),
                );
                line.stop();
            }
            if let Some(within) = facts.within {
                line.add(" ").italic(within).stop();
            }
            if facts.maker.is_none() && facts.place.is_none() {
                line.with(
                    " ",
                    Facts::day_first([facts.day, facts.month, facts.year]).as_deref(),
                );
            }
            line.with(
                ", ",
                facts
                    .volume
                    .map(|volume| format!("Vol. {volume}"))
                    .as_deref(),
            );
            line.with(", ", facts.issue);
            line.with(", ", facts.numbered_pages().as_deref()).stop();
        }
        Shape::Web => {
            line.add(facts.title).stop();
            if let Some(within) = facts.within {
                line.add(" ").italic(within).stop();
            }
            line.add(" [Online]");
            line.with(" ", facts.maker);
            let date = Facts::day_first([facts.day, facts.month, facts.year]);
            line.with(", ", date.as_deref()).stop();
            if let Some(seen) = Facts::day_first(facts.seen) {
                line.add(&format!(" [Cited: {seen}.]"));
            }
            line.with(" ", facts.url).stop();
        }
    }
    line
}

impl Sources {
    fn style_used(&self) -> CitationStyle {
        self.style.unwrap_or_default()
    }

    /// The source as a list of sources shows it, without a number.
    pub fn entry(&self, source: &CitedSource) -> Line {
        let facts = Facts::of(source);
        match self.style_used() {
            CitationStyle::Apa => apa(&facts),
            CitationStyle::Mla => mla(&facts),
            CitationStyle::Chicago | CitationStyle::Turabian => chicago(&facts),
            CitationStyle::Harvard => harvard(&facts),
            CitationStyle::Ieee => ieee(&facts),
            CitationStyle::Iso690 => iso690(&facts, false),
            CitationStyle::Iso690Numbers => iso690(&facts, true),
        }
    }

    /// All sources in the order of the list, each with its number when the style has numbers.
    /// `cited` are the tags in the order in which the text uses them.
    pub fn entries(&self, cited: &[String]) -> Vec<(Option<usize>, Line)> {
        let style = self.style_used();
        if style.is_numbered() {
            let mut list: Vec<&CitedSource> = self.list.iter().collect();
            let place = |source: &CitedSource| cited.iter().position(|tag| tag == source.tag());
            list.sort_by_key(|source| place(source).unwrap_or(usize::MAX));
            let numbered = list.into_iter().enumerate();
            return numbered
                .map(|(index, source)| (Some(index + 1), self.entry(source)))
                .collect();
        }
        let mut list: Vec<(String, Line)> = self
            .list
            .iter()
            .map(|source| {
                let line = self.entry(source);
                let key = line.text().to_lowercase();
                (key.trim_start_matches(['"', '\u{201C}']).to_owned(), line)
            })
            .collect();
        list.sort_by(|one, two| one.0.cmp(&two.0));
        list.into_iter().map(|(_, line)| (None, line)).collect()
    }

    /// The text of a citation. `cited` are the tags in the order in which the text uses them.
    pub fn citation(&self, citation: &Citation, cited: &[String]) -> String {
        let style = self.style_used();
        let number = |tag: &str| {
            let place = cited.iter().position(|own| own == tag);
            place.map(|place| (place + 1).to_string())
        };
        let each: Vec<String> = citation
            .items
            .iter()
            .map(|item| {
                // A placeholder has a name and nothing else yet.
                let is_known = |source: &&CitedSource| {
                    source.title().is_some()
                        || source.get("Year").is_some()
                        || !source.creators().is_empty()
                        || !source.contributors("Editor").is_empty()
                };
                let Some(source) = self.get(&item.tag).filter(is_known) else {
                    return item.tag.clone();
                };
                let text = if style.is_numbered() {
                    numbered(style, number(&item.tag).unwrap_or_default(), item)
                } else {
                    self.cited(style, source, item)
                };
                let mut whole = item.prefix.clone().unwrap_or_default();
                whole.push_str(&text);
                whole.push_str(item.suffix.as_deref().unwrap_or_default());
                whole
            })
            .filter(|text| !text.is_empty())
            .collect();
        match style {
            CitationStyle::Ieee => {
                let each: Vec<String> = each.iter().map(|text| format!("[{text}]")).collect();
                each.join(", ")
            }
            _ => format!("({})", each.join("; ")),
        }
    }

    /// What a citation says about one source in the styles with names.
    fn cited(&self, style: CitationStyle, source: &CitedSource, item: &CitedItem) -> String {
        let creators = match source.creators() {
            names if names.is_empty() => source.contributors("Editor"),
            names => names,
        };
        let names = match style {
            CitationStyle::Apa => last_names(&creators, [" & ", ", & "], 5),
            CitationStyle::Harvard => last_names(&creators, [" & ", " & "], 2),
            CitationStyle::Mla => last_names(&creators, [" and ", " and "], 3),
            _ => last_names(&creators, [" and ", ", and "], 3),
        };
        let title = source.get("ShortTitle").or(source.title());
        // The style without years tells works of the same people apart by their titles.
        let needs_title = style == CitationStyle::Mla
            && self
                .list
                .iter()
                .any(|other| other.tag() != source.tag() && other.creators() == creators);
        let mut parts: Vec<String> = Vec::new();
        if let Some(names) = names.clone().filter(|_| !item.no_author) {
            parts.push(names);
        }
        if let Some(title) = title {
            if !item.no_title && (names.is_none() || needs_title) {
                parts.push(title.to_owned());
            }
        }
        let mut text = parts.join(", ");
        let year = (style != CitationStyle::Mla && !item.no_year)
            .then(|| source.get("Year").unwrap_or("n.d."));
        let mut add = |before: &str, part: Option<String>| {
            if let Some(part) = part {
                if !text.is_empty() {
                    text.push_str(before);
                }
                text.push_str(&part);
            }
        };
        let (volume, own) = (item.volume.as_deref(), item.pages.as_deref());
        match style {
            CitationStyle::Apa | CitationStyle::Harvard => {
                add(", ", year.map(str::to_owned));
                add(", ", volume.map(|volume| format!("Vol. {volume}")));
                add(", ", own.map(pages));
            }
            CitationStyle::Mla => {
                add(" ", volume.map(str::to_owned));
                let between = if volume.is_some() { ": " } else { " " };
                add(between, own.map(str::to_owned));
            }
            CitationStyle::Iso690 => {
                add(", ", year.map(str::to_owned));
                add(" ", volume.map(|volume| format!("Vol. {volume}")));
                add(" ", own.map(pages));
            }
            _ => {
                add(" ", year.map(str::to_owned));
                add(", ", volume.map(str::to_owned));
                let between = if volume.is_some() { ":" } else { ", " };
                add(between, own.map(str::to_owned));
            }
        }
        text
    }
}

/// What a citation says about one source in the styles with numbers.
fn numbered(style: CitationStyle, number: String, item: &CitedItem) -> String {
    let more = [
        item.volume
            .as_deref()
            .map(|volume| format!("vol. {volume}")),
        item.pages.as_deref().map(pages),
    ];
    let mut text = number;
    for part in more.into_iter().flatten() {
        let between = if style == CitationStyle::Ieee {
            ", "
        } else {
            " "
        };
        text.push_str(between);
        text.push_str(&part);
    }
    text
}
