use crate::style::{FontSlot, FontSpec, RunStyle, SlotFont, TextStyle};
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::text_formatting::unicode::Script;
use ferroui_rendering_contracts::media::text_formatting::{TextShaper, TextShaperOptions};
use ferroui_rendering_contracts::media::{
    FontFamily, FontFeature, FontManager, FontStretch, FontStyle, FontWeight, GlyphTypeface,
    Typeface,
};
use ferroui_rendering_contracts::utilities::Locale;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// A font with what the layout asks of it. Lengths are in em.
pub struct Face {
    pub typeface: Rc<GlyphTypeface>,
    /// The room above the baseline, without the gap between lines.
    pub ascent: f64,
    pub descent: f64,
    /// The room a font wants between lines beside that.
    pub gap: f64,
    /// The distance of the middle of the underline below the baseline.
    pub underline_position: f64,
    pub underline_thickness: f64,
    /// The distance of the middle of the strikethrough above the baseline.
    pub strike_position: f64,
    pub strike_thickness: f64,
    pub cap_height: f64,
    /// Glyph and advance of U+0020 to U+007E; empty when the font misses one of them.
    pub(crate) ascii: Vec<(u16, f32)>,
}

impl Face {
    fn new(typeface: Rc<GlyphTypeface>) -> Self {
        let metrics = typeface.metrics();
        let em = f64::from(metrics.design_em_height.max(1));
        let (ascent, descent, gap) = line_metrics(&typeface).unwrap_or((
            f64::from(-metrics.ascent),
            f64::from(metrics.descent),
            f64::from(metrics.line_gap),
        ));
        let map = typeface.character_to_glyph_map();
        let ascii: Option<Vec<_>> = (0x20..0x7F)
            .map(|code| {
                let glyph = map.try_get_glyph(code)?;
                let advance = typeface.try_get_horizontal_glyph_advance(glyph)?;
                Some((glyph, (f64::from(advance) / em) as f32))
            })
            .collect();
        let thickness = |value: i32| {
            if value > 0 {
                f64::from(value) / em
            } else {
                0.05
            }
        };
        Self {
            ascent: ascent / em,
            descent: descent / em,
            gap: gap / em,
            underline_position: f64::from(metrics.underline_position.max(0)) / em,
            underline_thickness: thickness(metrics.underline_thickness),
            strike_position: match metrics.strikethrough_position {
                0 => 0.26,
                position => f64::from(-position) / em,
            },
            strike_thickness: thickness(metrics.strikethrough_thickness),
            cap_height: f64::from(metrics.cap_height) / em,
            ascii: ascii.unwrap_or_default(),
            typeface,
        }
    }

    pub(crate) fn covers(&self, codepoint: u32) -> bool {
        self.typeface
            .character_to_glyph_map()
            .contains_glyph(codepoint as i32)
    }
}

/// The ascent, descent and line gap as the word processors on Windows take them: the clipping
/// box of the `OS/2` table, with the gap of `hhea` as far as it is larger than that box, and the
/// typographic values where the font says so.
fn line_metrics(typeface: &GlyphTypeface) -> Option<(f64, f64, f64)> {
    let table = |tag: &[u8; 4]| {
        typeface
            .platform_typeface()
            .try_get_table(OpenTypeTag::from_bytes(tag[0], tag[1], tag[2], tag[3]))
    };
    let os2 = table(b"OS/2")?;
    let os2 = os2.span();
    let word = |data: &[u8], at: usize| {
        data.get(at..at + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let signed = |data: &[u8], at: usize| word(data, at).map(|value| f64::from(value as i16));
    const USE_TYPO_METRICS: u16 = 1 << 7;
    if word(os2, 62)? & USE_TYPO_METRICS != 0 {
        return Some((
            signed(os2, 68)?,
            -signed(os2, 70)?,
            signed(os2, 72)?.max(0.0),
        ));
    }
    let (ascent, descent) = (f64::from(word(os2, 74)?), f64::from(word(os2, 76)?));
    if ascent + descent <= 0.0 {
        return None;
    }
    let gap = table(b"hhea").and_then(|hhea| {
        let hhea = hhea.span();
        let (top, bottom, gap) = (signed(hhea, 4)?, signed(hhea, 6)?, signed(hhea, 8)?);
        Some((gap - ((ascent + descent) - (top - bottom))).max(0.0))
    });
    Some((ascent, descent, gap.unwrap_or(0.0)))
}

/// Fonts that stand in for a font that is not installed, the ones with the same widths first.
fn substitutes(family: &str) -> &'static [&'static str] {
    const SANS: &[&str] = &[
        "Liberation Sans",
        "Arimo",
        "Arial",
        "Helvetica Neue",
        "Helvetica",
        "DejaVu Sans",
    ];
    const SERIF: &[&str] = &[
        "Liberation Serif",
        "Tinos",
        "Times New Roman",
        "Times",
        "DejaVu Serif",
    ];
    const MONO: &[&str] = &[
        "Liberation Mono",
        "Cousine",
        "Courier New",
        "Menlo",
        "DejaVu Sans Mono",
    ];
    const HUMANIST: &[&str] = &[
        "Carlito",
        "Calibri",
        "Segoe UI",
        "Open Sans",
        "Liberation Sans",
        "Arial",
        "DejaVu Sans",
    ];
    const MINCHO: &[&str] = &[
        "MS Mincho",
        "Yu Mincho",
        "Hiragino Mincho ProN",
        "Noto Serif CJK JP",
        "IPAMincho",
        "IPAexMincho",
    ];
    const GOTHIC: &[&str] = &[
        "MS Gothic",
        "Yu Gothic",
        "Hiragino Sans",
        "Noto Sans CJK JP",
        "IPAPGothic",
        "IPAGothic",
        "IPAexGothic",
    ];
    const SONG: &[&str] = &[
        "SimSun",
        "Songti SC",
        "Noto Serif CJK SC",
        "AR PL UMing CN",
        "WenQuanYi Zen Hei",
    ];
    const HEI: &[&str] = &[
        "Microsoft YaHei",
        "PingFang SC",
        "Noto Sans CJK SC",
        "WenQuanYi Zen Hei",
    ];
    const MING: &[&str] = &[
        "PMingLiU",
        "Songti TC",
        "Noto Serif CJK TC",
        "AR PL UMing TW",
        "WenQuanYi Zen Hei",
    ];
    const KOREAN: &[&str] = &[
        "Malgun Gothic",
        "Batang",
        "Apple SD Gothic Neo",
        "Noto Sans CJK KR",
        "UnDotum",
        "Unifont",
    ];
    const MATH: &[&str] = &[
        "Cambria Math",
        "STIX Two Math",
        "Latin Modern Math",
        "Libertinus Math",
        "DejaVu Math TeX Gyre",
        "Caladea",
    ];
    let lower = family.to_lowercase();
    match lower.as_str() {
        "calibri" | "calibri light" | "carlito" => HUMANIST,
        "aptos"
        | "aptos display"
        | "aptos narrow"
        | "candara"
        | "corbel"
        | "segoe ui"
        | "segoe ui light"
        | "segoe ui semibold"
        | "trebuchet ms"
        | "gill sans mt"
        | "franklin gothic book" => HUMANIST,
        "cambria" => &[
            "Caladea",
            "Liberation Serif",
            "Times New Roman",
            "DejaVu Serif",
        ],
        "cambria math" => MATH,
        "arial"
        | "helvetica"
        | "helvetica neue"
        | "arial narrow"
        | "microsoft sans serif"
        | "arial unicode ms" => SANS,
        "times new roman" | "times" | "book antiqua" | "palatino linotype" | "garamond"
        | "constantia" | "century" | "bookman old style" | "century schoolbook" | "aptos serif" => {
            SERIF
        }
        "georgia" => &["Gelasio", "Liberation Serif", "DejaVu Serif"],
        "courier new" | "courier" | "lucida console" | "aptos mono" => MONO,
        "consolas" | "cascadia mono" | "cascadia code" => &[
            "Inconsolata",
            "DejaVu Sans Mono",
            "Liberation Mono",
            "Menlo",
        ],
        "verdana" | "tahoma" | "lucida sans unicode" | "lucida sans" => {
            &["DejaVu Sans", "Liberation Sans", "Arial"]
        }
        "comic sans ms" => &["Comic Neue", "Comic Relief", "Liberation Sans"],
        "ms mincho" | "ms pmincho" | "yu mincho" | "ｍｓ 明朝" | "ｍｓ ｐ明朝" | "游明朝"
        | "hg明朝b" | "meiryo mincho" => MINCHO,
        "ms gothic"
        | "ms pgothic"
        | "ms ui gothic"
        | "yu gothic"
        | "yu gothic light"
        | "meiryo"
        | "ｍｓ ゴシック"
        | "ｍｓ ｐゴシック"
        | "游ゴシック"
        | "游ゴシック light"
        | "メイリオ" => GOTHIC,
        "simsun" | "nsimsun" | "宋体" | "新宋体" | "fangsong" | "仿宋" | "kaiti" | "楷体"
        | "stsong" | "stzhongsong" => SONG,
        "simhei" | "microsoft yahei" | "黑体" | "微软雅黑" | "dengxian" | "等线" | "等线 light"
        | "dengxian light" => HEI,
        "pmingliu" | "mingliu" | "新細明體" | "細明體" | "microsoft jhenghei" | "dfkai-sb"
        | "標楷體" | "微軟正黑體" => MING,
        "malgun gothic" | "batang" | "gulim" | "dotum" | "맑은 고딕" | "바탕" | "굴림" | "돋움" => {
            KOREAN
        }
        _ if lower.contains("mono") || lower.contains("courier") || lower.contains("console") => {
            MONO
        }
        _ if lower.contains("serif") && !lower.contains("sans") || lower.contains("roman") => SERIF,
        _ => &[],
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FaceKey {
    family: Arc<str>,
    weight: u16,
    italic: bool,
}

type Fallbacks = FxHashMap<(FaceKey, Script), Vec<Rc<Face>>>;

/// The fonts and styles of the current thread, with the font manager and the text shaper of the
/// running platform. One context serves all documents.
pub struct TextContext {
    fonts: Rc<FontManager>,
    shaper: Rc<TextShaper>,
    styles: RefCell<FxHashMap<RunStyle, Rc<TextStyle>>>,
    faces: RefCell<FxHashMap<FaceKey, Rc<Face>>>,
    /// The fonts that took over for a font, by script: they are asked first for the next
    /// character, so a text stays in one font.
    fallbacks: RefCell<Fallbacks>,
    /// The characters that no font has.
    missing: RefCell<FxHashSet<(FaceKey, u32)>>,
}

impl Default for TextContext {
    fn default() -> Self {
        Self::new()
    }
}

impl TextContext {
    pub fn new() -> Self {
        Self::with(FontManager::current(), TextShaper::current())
    }

    pub fn with(fonts: Rc<FontManager>, shaper: Rc<TextShaper>) -> Self {
        Self {
            fonts,
            shaper,
            styles: RefCell::default(),
            faces: RefCell::default(),
            fallbacks: RefCell::default(),
            missing: RefCell::default(),
        }
    }

    /// The context of this thread.
    pub fn current() -> Rc<Self> {
        ferroui_rendering_contracts::ferro_thread_local! {
            static CONTEXT: RefCell<Option<Rc<TextContext>>> = const { RefCell::new(None) };
        }
        CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            let fonts = FontManager::current();
            match &*context {
                Some(known) if Rc::ptr_eq(&known.fonts, &fonts) => known.clone(),
                _ => context.insert(Rc::new(Self::new())).clone(),
            }
        })
    }

    pub(crate) fn shaper(&self) -> &TextShaper {
        &self.shaper
    }

    /// Forgets the fonts, after some were added or removed. What was shaped before keeps its
    /// fonts; the caller shapes it again.
    pub fn clear(&self) {
        self.styles.borrow_mut().clear();
        self.faces.borrow_mut().clear();
        self.fallbacks.borrow_mut().clear();
        self.missing.borrow_mut().clear();
    }

    /// Whether a font of this name is installed.
    pub fn has_family(&self, family: &str) -> bool {
        self.installed(family, FontStyle::Normal, FontWeight::Normal)
            .is_some()
    }

    fn installed(
        &self,
        family: &str,
        style: FontStyle,
        weight: FontWeight,
    ) -> Option<Rc<GlyphTypeface>> {
        let typeface =
            Typeface::with_style(FontFamily::new(family), style, weight, FontStretch::Normal);
        let found = self.fonts.try_get_glyph_typeface(&typeface)?;
        // The font manager answers with its default font for a family it does not have.
        let same = |name: &str| name.eq_ignore_ascii_case(family);
        let names = || {
            found
                .family_names()
                .values()
                .any(|name| same(name) || name.to_lowercase() == family.to_lowercase())
        };
        (same(found.family_name()) || same(found.typographic_family_name()) || names())
            .then_some(found)
    }

    /// The face of a font, or of the one that stands in for it.
    pub fn face(&self, family: &Arc<str>, weight: u16, italic: bool) -> Rc<Face> {
        let key = FaceKey {
            family: family.clone(),
            weight,
            italic,
        };
        if let Some(face) = self.faces.borrow().get(&key) {
            return face.clone();
        }
        let style = if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let font_weight = FontWeight::from(i32::from(weight.clamp(1, 1000)));
        // A font name can list alternatives.
        let named = family
            .split([',', ';'])
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let typeface = named
            .clone()
            .find_map(|name| self.installed(name, style, font_weight))
            .or_else(|| {
                named
                    .flat_map(substitutes)
                    .find_map(|name| self.installed(name, style, font_weight))
            })
            .or_else(|| {
                let narrow = || substitutes("calibri").iter();
                narrow().find_map(|name| self.installed(name, style, font_weight))
            })
            .or_else(|| {
                let default = self.fonts.default_font_family().clone();
                self.fonts.try_get_glyph_typeface(&Typeface::with_style(
                    default,
                    style,
                    font_weight,
                    FontStretch::Normal,
                ))
            })
            .unwrap_or_else(|| Typeface::default_typeface().glyph_typeface());
        let face = Rc::new(Face::new(typeface));
        self.faces.borrow_mut().insert(key, face.clone());
        face
    }

    /// The font for a character that the font of its run does not have.
    pub(crate) fn fallback(
        &self,
        spec: &FontSpec,
        codepoint: u32,
        script: Script,
    ) -> Option<Rc<Face>> {
        let key = FaceKey {
            family: spec.family.clone(),
            weight: spec.weight,
            italic: spec.italic,
        };
        let by_script = (key.clone(), script);
        if let Some(known) = self.fallbacks.borrow().get(&by_script) {
            if let Some(face) = known.iter().find(|face| face.covers(codepoint)) {
                return Some(face.clone());
            }
        }
        let by_character = (key, codepoint);
        if self.missing.borrow().contains(&by_character) {
            return None;
        }
        let style = if spec.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let weight = FontWeight::from(i32::from(spec.weight.clamp(1, 1000)));
        let family = spec
            .family
            .split([',', ';'])
            .map(str::trim)
            .find(|name| !name.is_empty())
            .map(FontFamily::new);
        let typeface = self.fonts.try_match_character(
            codepoint as i32,
            style,
            weight,
            FontStretch::Normal,
            family.as_ref(),
            None,
        );
        let face = typeface
            .and_then(|typeface| self.fonts.try_get_glyph_typeface(&typeface))
            .map(|typeface| Rc::new(Face::new(typeface)))
            .filter(|face| face.covers(codepoint));
        match &face {
            Some(face) => self
                .fallbacks
                .borrow_mut()
                .entry(by_script)
                .or_default()
                .push(face.clone()),
            None => {
                self.missing.borrow_mut().insert(by_character);
            }
        }
        face
    }

    /// The fonts of a style. Equal styles give one value, so a caller can keep it beside its own
    /// run properties.
    pub fn style(&self, style: &RunStyle) -> Rc<TextStyle> {
        if let Some(known) = self.styles.borrow().get(style) {
            return known.clone();
        }
        let culture = style
            .language
            .as_deref()
            .and_then(|tag| tag.parse::<Locale>().ok())
            .unwrap_or(Locale::UNKNOWN);
        // Spacing is not scaled with the characters.
        let spacing = f64::from(style.spacing) / f64::from(style.scale.max(0.01));
        let slots: [SlotFont; 4] = std::array::from_fn(|slot| {
            let spec = &style.fonts[slot];
            let face = self.face(&spec.family, spec.weight, spec.italic);
            let options = TextShaperOptions::with_all(
                face.typeface.clone(),
                f64::from(spec.size),
                0,
                Some(culture.clone()),
                0.0,
                spacing,
                None,
            );
            SlotFont { face, options }
        });
        let same = std::array::from_fn(|slot| {
            let first = (0..slot).find(|&other| {
                Rc::ptr_eq(&slots[other].face, &slots[slot].face)
                    && style.fonts[other].size.to_bits() == style.fonts[slot].size.to_bits()
            });
            first.unwrap_or(slot) as u8
        });
        let off = |tag: &str| FontFeature {
            tag: tag.into(),
            value: 0,
            ..FontFeature::default()
        };
        let mut plain: Vec<FontFeature> = Vec::new();
        if !style.kerning {
            plain.push(off("kern"));
        }
        if !style.ligatures {
            plain.extend([off("liga"), off("clig")]);
        }
        if !style.contextual {
            plain.push(off("calt"));
        }
        let direct = plain.len() == 4 && style.features.is_empty();
        plain.extend(style.features.iter().cloned());
        let list = |features: Vec<FontFeature>| (!features.is_empty()).then(|| Rc::new(features));
        let resolved = Rc::new(TextStyle {
            slots,
            same,
            plain_features: list(plain),
            complex_features: list(style.features.clone()),
            direct,
            style: style.clone(),
        });
        self.styles
            .borrow_mut()
            .insert(style.clone(), resolved.clone());
        resolved
    }

    /// The ascent, descent and gap of a line with text of this style and nothing else.
    pub fn line_metrics(&self, style: &TextStyle, slot: FontSlot) -> (f64, f64, f64) {
        let (face, size) = (style.face(slot), style.size(slot));
        (face.ascent * size, face.descent * size, face.gap * size)
    }
}
