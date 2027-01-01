use super::common::*;
use crate::content::StoryId;
use crate::Str;
use std::sync::Arc;

named! {
    pub enum SectionStart {
        NextPage = "nextPage",
        NextColumn = "nextColumn",
        Continuous = "continuous",
        EvenPage = "evenPage",
        OddPage = "oddPage",
    }
}

named! {
    /// Which pages a header or footer is for.
    pub enum PageKind { Default = "default", First = "first", Even = "even", }
}

/// The size of the paper in twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageSize {
    pub width: i32,
    pub height: i32,
    pub landscape: bool,
    /// The number of the paper size of the printer.
    pub code: Option<i32>,
}

/// The margins in twips. A negative top or bottom margin does not grow with the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageMargins {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
    pub header: i32,
    pub footer: i32,
    pub gutter: i32,
}

/// The columns of a section, in twips.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Columns {
    pub count: u16,
    pub space: i32,
    pub separator: bool,
    /// Width and room behind it of each column; empty for columns of one width.
    pub widths: Vec<(i32, i32)>,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            count: 1,
            space: 720,
            separator: false,
            widths: Vec::new(),
        }
    }
}

named! {
    pub enum NumberFormat {
        Decimal = "decimal",
        UpperRoman = "upperRoman",
        LowerRoman = "lowerRoman",
        UpperLetter = "upperLetter",
        LowerLetter = "lowerLetter",
        Ordinal = "ordinal",
        CardinalText = "cardinalText",
        OrdinalText = "ordinalText",
        Hex = "hex",
        Chicago = "chicago",
        IdeographDigital = "ideographDigital",
        JapaneseCounting = "japaneseCounting",
        Aiueo = "aiueo",
        Iroha = "iroha",
        DecimalFullWidth = "decimalFullWidth",
        DecimalHalfWidth = "decimalHalfWidth",
        JapaneseLegal = "japaneseLegal",
        JapaneseDigitalTenThousand = "japaneseDigitalTenThousand",
        DecimalEnclosedCircle = "decimalEnclosedCircle",
        DecimalFullWidth2 = "decimalFullWidth2",
        AiueoFullWidth = "aiueoFullWidth",
        IrohaFullWidth = "irohaFullWidth",
        DecimalZero = "decimalZero",
        Bullet = "bullet",
        Ganada = "ganada",
        Chosung = "chosung",
        DecimalEnclosedFullstop = "decimalEnclosedFullstop",
        DecimalEnclosedParen = "decimalEnclosedParen",
        DecimalEnclosedCircleChinese = "decimalEnclosedCircleChinese",
        IdeographEnclosedCircle = "ideographEnclosedCircle",
        IdeographTraditional = "ideographTraditional",
        IdeographZodiac = "ideographZodiac",
        IdeographZodiacTraditional = "ideographZodiacTraditional",
        TaiwaneseCounting = "taiwaneseCounting",
        IdeographLegalTraditional = "ideographLegalTraditional",
        TaiwaneseCountingThousand = "taiwaneseCountingThousand",
        TaiwaneseDigital = "taiwaneseDigital",
        ChineseCounting = "chineseCounting",
        ChineseLegalSimplified = "chineseLegalSimplified",
        ChineseCountingThousand = "chineseCountingThousand",
        KoreanDigital = "koreanDigital",
        KoreanCounting = "koreanCounting",
        KoreanLegal = "koreanLegal",
        KoreanDigital2 = "koreanDigital2",
        VietnameseCounting = "vietnameseCounting",
        RussianLower = "russianLower",
        RussianUpper = "russianUpper",
        None = "none",
        NumberInDash = "numberInDash",
        Hebrew1 = "hebrew1",
        Hebrew2 = "hebrew2",
        ArabicAlpha = "arabicAlpha",
        ArabicAbjad = "arabicAbjad",
        HindiVowels = "hindiVowels",
        HindiConsonants = "hindiConsonants",
        HindiNumbers = "hindiNumbers",
        HindiCounting = "hindiCounting",
        ThaiLetters = "thaiLetters",
        ThaiNumbers = "thaiNumbers",
        ThaiCounting = "thaiCounting",
        BahtText = "bahtText",
        DollarText = "dollarText",
        Custom = "custom",
    }
}

/// How pages are numbered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PageNumbers {
    pub format: Option<NumberFormat>,
    /// The number of the first page of the section; the pages go on counting without it.
    pub start: Option<i32>,
    /// The level of the heading whose number goes in front.
    pub chapter_style: Option<u8>,
    pub chapter_separator: Option<Str>,
}

named! {
    pub enum LineNumberRestart { NewPage = "newPage", NewSection = "newSection", Continuous = "continuous", }
}

/// Numbers beside the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineNumbers {
    /// Every line whose number is a multiple of it shows the number.
    pub every: i32,
    pub start: i32,
    /// Twips between number and text; absent for the distance the program takes.
    pub distance: Option<i32>,
    pub restart: LineNumberRestart,
}

named! {
    pub enum GridKind {
        Default = "default",
        Lines = "lines",
        LinesAndChars = "linesAndChars",
        SnapToChars = "snapToChars",
    }
}

/// The grid of East Asian pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DocGrid {
    pub kind: GridKind,
    /// Twips from line to line.
    pub line_pitch: i32,
    /// 4096ths of a point added to the width of a character.
    pub char_space: i32,
}

named! {
    pub enum BorderOffset { Page = "page", Text = "text", }
}
named! {
    pub enum BorderDisplay { AllPages = "allPages", FirstPage = "firstPage", NotFirstPage = "notFirstPage", }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageBorders {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    pub offset_from: BorderOffset,
    pub display: BorderDisplay,
    pub in_front: bool,
}

named! {
    pub enum NotePosition {
        PageBottom = "pageBottom",
        BeneathText = "beneathText",
        SectionEnd = "sectEnd",
        DocumentEnd = "docEnd",
    }
}
named! {
    pub enum NoteRestart { Continuous = "continuous", EachSection = "eachSect", EachPage = "eachPage", }
}

/// How footnotes or endnotes are numbered and placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NoteProps {
    pub position: Option<NotePosition>,
    pub format: Option<NumberFormat>,
    pub start: Option<i32>,
    pub restart: Option<NoteRestart>,
}

/// A header or footer of a section. A section without one takes that of the section before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeaderRef {
    pub footer: bool,
    pub kind: PageKind,
    pub story: StoryId,
}

properties! {
    /// The properties of a section: paper, margins, columns, headers.
    pub struct SectionProps {
        headers: Vec<HeaderRef>,
        footnotes: NoteProps,
        endnotes: NoteProps,
        start: SectionStart,
        page_size: PageSize,
        margins: PageMargins,
        paper_source: (Option<i32>, Option<i32>),
        borders: Arc<PageBorders>,
        line_numbers: LineNumbers,
        page_numbers: PageNumbers,
        columns: Columns,
        form_protection: bool,
        vertical_align: VerticalAlign,
        no_endnotes: bool,
        /// The first page has headers of its own.
        title_page: bool,
        text_direction: TextDirection,
        right_to_left: bool,
        right_gutter: bool,
        grid: DocGrid,
        change: Arc<PropertyChange<SectionProps>>,
    }
}

impl SectionProps {
    /// A page of US letter paper with margins of an inch.
    pub fn letter() -> Self {
        Self {
            page_size: Some(PageSize {
                width: 12_240,
                height: 15_840,
                landscape: false,
                code: None,
            }),
            margins: Some(PageMargins {
                top: 1440,
                right: 1440,
                bottom: 1440,
                left: 1440,
                header: 720,
                footer: 720,
                gutter: 0,
            }),
            columns: Some(Columns::default()),
            ..Self::default()
        }
    }

    pub fn size(&self) -> PageSize {
        self.page_size.unwrap_or(PageSize {
            width: 12_240,
            height: 15_840,
            landscape: false,
            code: None,
        })
    }

    pub fn page_margins(&self) -> PageMargins {
        self.margins.unwrap_or(PageMargins {
            top: 1440,
            right: 1440,
            bottom: 1440,
            left: 1440,
            header: 720,
            footer: 720,
            gutter: 0,
        })
    }

    /// The header or footer this section states for a kind of page.
    pub fn header(&self, footer: bool, kind: PageKind) -> Option<StoryId> {
        let headers = self.headers.as_ref()?;
        headers
            .iter()
            .find(|header| header.footer == footer && header.kind == kind)
            .map(|header| header.story)
    }
}
