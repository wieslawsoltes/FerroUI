//! The two forms of ISO/IEC 29500: Transitional, which nearly all files have, and Strict, with
//! other names of the namespaces and of some attributes, and with signs behind percentages.
//!
//! Everything here reads both forms, and has the names of the Transitional one in memory. So a
//! package needs a pass over its parts only where it is written in the other form than it came
//! in. Measures need none: both forms take numbers as well as numbers with a unit.

use super::Package;
use crate::password::HashAlgorithm;
use crate::xml::{decode, Attribute, Node, Writer};
use crate::{ct, rel, units, Element, Ns, Result};

const RELATIONSHIPS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";
const TRANSITIONAL: &str = "http://schemas.openxmlformats.org/";
const STRICT: &str = "http://purl.oclc.org/ooxml/";

/// The attributes of DrawingML that are shares, in thousandths of a percent.
const SHARES: &[(&[&str], &[&str])] = &[
    (
        &[
            "alpha", "alphaMod", "alphaOff", "blue", "blueMod", "blueOff", "green", "greenMod",
            "greenOff", "hueMod", "lum", "lumMod", "lumOff", "red", "redMod", "redOff", "sat",
            "satMod", "satOff", "shade", "tint", "spcPct", "buSzPct",
        ],
        &["val"],
    ),
    (&["scrgbClr"], &["r", "g", "b"]),
    (&["hslClr", "hsl"], &["sat", "lum"]),
    (&["gs"], &["pos"]),
    (
        &["srcRect", "fillRect", "fillToRect", "tileRect"],
        &["l", "t", "r", "b"],
    ),
    (&["tile", "outerShdw", "xfrm"], &["sx", "sy"]),
    (
        &["reflection"],
        &["stA", "stPos", "endA", "endPos", "sx", "sy"],
    ),
    (&["relOff"], &["tx", "ty"]),
    (&["ds"], &["d", "sp"]),
    (&["miter"], &["lim"]),
    (&["normAutofit"], &["fontScale", "lnSpcReduction"]),
    (&["rPr", "defRPr", "endParaRPr"], &["baseline"]),
    (&["lum"], &["bright", "contrast"]),
    (&["alphaModFix", "tint"], &["amt"]),
    (&["alphaBiLevel", "biLevel"], &["thresh"]),
    (&["alphaRepl"], &["a"]),
    (&["camera"], &["zoom"]),
];

/// The attributes of slides and of diagrams that are shares, in thousandths of a percent.
const SHARES_OF_SLIDES: &[(&[&str], &[&str])] = &[
    (&["cTn"], &["spd", "accel", "decel"]),
    (&["tmPct"], &["val"]),
    (&["cMediaNode"], &["vol"]),
    (&["by", "from", "to", "rCtr"], &["x", "y"]),
    (&["rgb"], &["r", "g", "b"]),
    (&["hsl"], &["s", "l"]),
    (&["tav"], &["tm"]),
    (&["restoredLeft", "restoredTop"], &["sz"]),
];
const SHARES_OF_DIAGRAMS: &[(&[&str], &[&str])] = &[(
    &["prSet"],
    &[
        "custScaleX",
        "custScaleY",
        "custLinFactX",
        "custLinFactY",
        "custLinFactNeighborX",
        "custLinFactNeighborY",
        "custRadScaleRad",
        "custRadScaleInc",
    ],
)];

/// The attributes of charts that are shares, in percent.
const SHARES_OF_CHARTS: &[(&[&str], &[&str])] = &[(
    &[
        "gapWidth",
        "gapDepth",
        "overlap",
        "bubbleScale",
        "holeSize",
        "secondPieSize",
        "lblOffset",
        "hPercent",
        "depthPercent",
        "thickness",
    ],
    &["val"],
)];

/// The sides of indents and of the borders and margins of cells: as they are in Transitional
/// files, and as the sides where a line starts and ends.
const SIDES: [(&str, &str); 4] = [
    ("left", "start"),
    ("right", "end"),
    ("leftChars", "startChars"),
    ("rightChars", "endChars"),
];

const TEXT_DIRECTIONS: [(&str, &str); 6] = [
    ("lrTb", "tb"),
    ("tbRl", "rl"),
    ("btLr", "lr"),
    ("lrTbV", "tbV"),
    ("tbRlV", "rlV"),
    ("tbLrV", "lrV"),
];

/// The parts of a style of a table, with their bits in the value that stood for all of them.
const LOOK: [(&str, u32); 6] = [
    ("firstRow", 0x20),
    ("lastRow", 0x40),
    ("firstColumn", 0x80),
    ("lastColumn", 0x100),
    ("noHBand", 0x200),
    ("noVBand", 0x400),
];

/// The places of a cell in its table, in the order of the digits that stood for them.
const PLACES: [&str; 12] = [
    "firstRow",
    "lastRow",
    "firstColumn",
    "lastColumn",
    "oddVBand",
    "evenVBand",
    "oddHBand",
    "evenHBand",
    "firstRowLastColumn",
    "firstRowFirstColumn",
    "lastRowLastColumn",
    "lastRowFirstColumn",
];

/// What a relationship is called in the Transitional form.
pub(super) fn transitional_type(rel_type: &str) -> Option<String> {
    Some(match rel_type.strip_prefix(RELATIONSHIPS)? {
        "extendedProperties" => rel::EXTENDED_FILE_PROPERTIES.to_owned(),
        "customProperties" => rel::CUSTOM_FILE_PROPERTIES.to_owned(),
        name => format!("{}{name}", super::RELATIONSHIPS),
    })
}

/// What a relationship is called in the Strict form.
pub(super) fn strict_type(rel_type: &str) -> Option<String> {
    let name = match rel_type {
        rel::EXTENDED_FILE_PROPERTIES => "extendedProperties",
        rel::CUSTOM_FILE_PROPERTIES => "customProperties",
        _ => rel_type.strip_prefix(super::RELATIONSHIPS)?,
    };
    Some(format!("{RELATIONSHIPS}{name}"))
}

/// The names of namespaces in a text that the form does not have, with their places.
fn foreign_names(text: &str, strict: bool) -> impl Iterator<Item = (usize, &str, Ns)> {
    let prefix = if strict { TRANSITIONAL } else { STRICT };
    text.match_indices(prefix).filter_map(move |(at, _)| {
        let rest = &text[at..];
        let end = rest.find(['"', '\'', ' ', ';', '<', ')']);
        let name = &rest[..end.unwrap_or(rest.len())];
        let ns = Ns::known(name)?;
        ns.strict_uri().is_some().then_some((at, name, ns))
    })
}

fn rename(
    names: &[(&'static str, &'static str)],
    name: &str,
    strict: bool,
) -> Option<&'static str> {
    names.iter().find_map(|&(old, new)| {
        let (from, to) = if strict { (old, new) } else { (new, old) };
        (from == name).then_some(to)
    })
}

/// Writes a share with its sign or without. `whole` is what stands for one percent.
fn change_share(element: &mut Element, name: &str, whole: i32, strict: bool) {
    let wanted = element
        .attributes
        .iter_mut()
        .filter(|attribute| attribute.local == name);
    for attribute in wanted {
        let has_sign = attribute.value.ends_with('%');
        if strict && !has_sign {
            if let Ok(number) = attribute.value.trim().parse::<i64>() {
                let share = number as f64 / f64::from(whole);
                attribute.value = format!("{share}%").into();
            }
        } else if !strict && has_sign {
            if let Some(share) = units::percent(&attribute.value) {
                let share = share as f64 / 1000.0 * f64::from(whole);
                attribute.value = (share.round() as i64).to_string().into();
            }
        }
    }
}

/// Writes the shares among the attributes of an element, as a table names them.
fn change_shares(element: &mut Element, table: &[(&[&str], &[&str])], whole: i32, strict: bool) {
    let local = element.local.clone();
    let wanted = table
        .iter()
        .filter(|(elements, _)| elements.contains(&&*local));
    for name in wanted.flat_map(|(_, attributes)| *attributes) {
        change_share(element, name, whole, strict);
    }
}

/// Writes one value that stood for several as several ones.
fn split_value<'a>(element: &mut Element, parts: impl Iterator<Item = (&'a str, bool)>) {
    for (name, is_on) in parts {
        if element.attr_ns(element.ns, name).is_none() {
            element.set_attr(element.ns, name, if is_on { "1" } else { "0" });
        }
    }
    element.remove_attr(element.ns, "val");
}

/// Adds an attribute in front of the others.
fn put_first(element: &mut Element, name: &str, value: String) {
    let attribute = Attribute {
        ns: element.ns,
        local: name.into(),
        value: value.into(),
    };
    element.attributes.insert(0, attribute);
}

/// The password against changes, whose function had a number.
fn change_password(element: &mut Element, strict: bool) {
    const NAMES: [(&str, &str); 4] = [
        ("cryptAlgorithmSid", "algorithmName"),
        ("hash", "hashValue"),
        ("salt", "saltValue"),
        ("cryptSpinCount", "spinCount"),
    ];
    if !strict {
        // The newer names belong to both forms.
        return;
    }
    for attribute in &mut element.attributes {
        let Some((old, new)) = NAMES.iter().find(|(old, _)| attribute.local == *old) else {
            continue;
        };
        if *old == "cryptAlgorithmSid" {
            if let Some(algorithm) = HashAlgorithm::parse(&attribute.value) {
                attribute.value = algorithm.name().into();
            }
        }
        attribute.local = (*new).into();
    }
    element
        .attributes
        .retain(|attribute| !attribute.local.starts_with("crypt"));
}

fn change_words(element: &mut Element, parent: Option<&str>, strict: bool) {
    let ns = element.ns;
    let change_value = |element: &mut Element, names: &[(&'static str, &'static str)]| {
        let value = element.attr_ns(ns, "val");
        if let Some(value) = value.and_then(|value| rename(names, value, strict)) {
            element.set_attr(ns, "val", value);
        }
    };
    match &*element.local.clone() {
        side @ ("left" | "right" | "start" | "end")
            if matches!(
                parent,
                Some("tblBorders" | "tcBorders" | "tblCellMar" | "tcMar")
            ) =>
        {
            if let Some(name) = rename(&SIDES, side, strict) {
                element.local = name.into();
            }
        }
        "ind" => {
            for attribute in &mut element.attributes {
                if let Some(name) = rename(&SIDES, &attribute.local, strict) {
                    attribute.local = name.into();
                }
            }
        }
        "jc" | "lvlJc" | "tab" => change_value(element, &SIDES),
        "textDirection" => change_value(element, &TEXT_DIRECTIONS),
        "w" => change_share(element, "val", 1, strict),
        "zoom" => change_share(element, "percent", 1, strict),
        "documentProtection" | "writeProtection" => change_password(element, strict),
        "tblLook" if strict => {
            let value = element.attr_ns(ns, "val");
            let bits = value.and_then(|value| u32::from_str_radix(value, 16).ok());
            if let Some(bits) = bits {
                split_value(
                    element,
                    LOOK.map(|(name, bit)| (name, bits & bit != 0)).into_iter(),
                );
            }
        }
        "tblLook" if !strict && element.attr_ns(ns, "val").is_none() => {
            let on = |name| units::on_off(Some(element.attr_ns(ns, name).unwrap_or("0")));
            let bits = LOOK.iter().filter(|(name, _)| on(name));
            let bits: u32 = bits.map(|(_, bit)| bit).sum();
            put_first(element, "val", format!("{bits:04X}"));
        }
        "cnfStyle" if !strict && element.attr_ns(ns, "val").is_none() => {
            let on = |name| units::on_off(Some(element.attr_ns(ns, name).unwrap_or("0")));
            let digits = PLACES.iter().map(|name| if on(name) { '1' } else { '0' });
            let digits: String = digits.collect();
            put_first(element, "val", digits);
        }
        "cnfStyle" if strict => {
            if let Some(value) = element.attr_ns(ns, "val").map(str::to_owned) {
                let digits = value.bytes().map(|digit| digit == b'1');
                split_value(element, PLACES.into_iter().zip(digits));
            }
        }
        _ => {}
    }
    if element.attr_ns(ns, "type") == Some("pct") {
        change_share(element, "w", 50, strict);
    }
}

fn change(element: &mut Element, parent: Option<(Ns, &str)>, strict: bool) {
    for attribute in &mut element.attributes {
        let value = &*attribute.value;
        let mut changed = String::new();
        let mut done = 0;
        for (at, name, ns) in foreign_names(value, strict) {
            let other = if strict {
                ns.strict_uri()
            } else {
                Some(ns.uri().to_string())
            };
            changed.push_str(&value[done..at]);
            changed.push_str(other.as_deref().unwrap_or(name));
            done = at + name.len();
        }
        if done > 0 {
            changed.push_str(&value[done..]);
            attribute.value = changed.into();
        }
    }
    match element.ns {
        Ns::W => {
            let parent = parent.filter(|(ns, _)| *ns == Ns::W).map(|(_, name)| name);
            change_words(element, parent, strict);
        }
        Ns::A => change_shares(element, SHARES, 1000, strict),
        Ns::P => change_shares(element, SHARES_OF_SLIDES, 1000, strict),
        Ns::DGM => change_shares(element, SHARES_OF_DIAGRAMS, 1000, strict),
        Ns::C => change_shares(element, SHARES_OF_CHARTS, 1, strict),
        _ => {}
    }
    let own = (element.ns, element.local.clone());
    for child in &mut element.children {
        if let Node::Element(child) = child {
            change(child, Some((own.0, &own.1)), strict);
        }
    }
}

/// Says at the root of a main part which form the file has.
fn note_form(root: &mut Element, strict: bool) {
    let ns = match (root.ns, &*root.local) {
        // Attributes of word processing have the namespace of their elements.
        (Ns::W, "document") => Ns::W,
        (Ns::X, "workbook") | (Ns::P, "presentation") => Ns::NONE,
        _ => return,
    };
    if strict {
        root.set_attr(ns, "conformance", "strict");
    } else {
        root.remove_attr(ns, "conformance");
    }
}

impl Package {
    /// Whether the package is written in the Strict form of ISO/IEC 29500. A package that was
    /// opened has the form of its file.
    pub fn is_strict(&self) -> bool {
        self.strict
    }

    /// Brings every part into the Strict form, or all of them into the Transitional one. Call it
    /// when the parts are complete: what is put into a Strict package later may have the other
    /// form.
    ///
    /// Drawings in VML have no place in the Strict form. They are left as they are, which is what
    /// Word does too.
    ///
    /// # Errors
    ///
    /// Parts that are damaged.
    pub fn set_strict(&mut self, strict: bool) -> Result<()> {
        if !strict && !self.strict {
            return Ok(());
        }
        self.strict = strict;
        for part in &mut self.parts {
            let kind = part.content_type();
            if !kind.ends_with("xml") || kind == ct::CORE_FILE_PROPERTIES {
                continue;
            }
            let data = part.data()?;
            let text = decode(&data)?;
            // On the way back a part with the usual names can still have values of the other form.
            if strict && foreign_names(&text, strict).next().is_none() {
                continue;
            }
            let mut root = Element::parse(&text)?;
            change(&mut root, None, strict);
            note_form(&mut root, strict);
            let mut writer = Writer::part();
            writer.set_strict(strict);
            writer.element(&root);
            part.set_data(writer.finish());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "/word/document.xml";

    fn package(content: &str) -> Package {
        let mut package = Package::new();
        let text = format!(
            "<w:document xmlns:w=\"{}\" xmlns:a=\"{}\"><w:body>{content}</w:body></w:document>",
            Ns::W.uri(),
            Ns::A.uri()
        );
        package.add_related(
            "/",
            rel::OFFICE_DOCUMENT,
            MAIN,
            ct::WORD_DOCUMENT,
            text.into_bytes(),
        );
        package.add_related(
            "/",
            rel::EXTENDED_FILE_PROPERTIES,
            "/docProps/app.xml",
            ct::EXTENDED_FILE_PROPERTIES,
            b"<a/>".to_vec(),
        );
        package
    }

    fn body(package: &Package) -> Element {
        let root = package.part(MAIN).unwrap().element().unwrap();
        root.child(Ns::W, "body").unwrap().clone()
    }

    fn text(package: &Package) -> String {
        String::from_utf8(package.part(MAIN).unwrap().data().unwrap().to_vec()).unwrap()
    }

    #[test]
    fn a_strict_package_says_so_everywhere() {
        let mut package = package("<w:p/>");
        package.set_strict(true).unwrap();
        let text = text(&package);
        assert!(text.contains("xmlns:w=\"http://purl.oclc.org/ooxml/wordprocessingml/main\""));
        assert!(text.contains("w:conformance=\"strict\""));
        assert!(!text.contains(TRANSITIONAL));

        // The names are the usual ones when it is opened again.
        let again = Package::open(package.save().unwrap()).unwrap();
        assert!(again.is_strict());
        assert_eq!(again.main_document().as_deref(), Some(MAIN));
        assert_eq!(
            again.related("/", rel::EXTENDED_FILE_PROPERTIES).as_deref(),
            Some("/docProps/app.xml")
        );
        assert!(body(&again).child(Ns::W, "p").is_some());
    }

    #[test]
    fn values_have_the_words_of_the_form() {
        let old = "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"720\"/></w:tabs>\
                   <w:ind w:left=\"720\" w:hanging=\"360\"/><w:jc w:val=\"right\"/></w:pPr>\
                   <w:r><w:rPr><w:w w:val=\"150\"/></w:rPr><w:tab/></w:r></w:p>\
                   <w:tbl><w:tblPr><w:tblW w:w=\"2500\" w:type=\"pct\"/><w:tblBorders>\
                   <w:left w:val=\"single\"/></w:tblBorders></w:tblPr></w:tbl>\
                   <a:lumMod val=\"62500\"/><a:hueOff val=\"100\"/>\
                   <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"/>";
        let new = [
            "<w:tab w:val=\"start\" w:pos=\"720\"/>",
            "<w:ind w:start=\"720\" w:hanging=\"360\"/>",
            "<w:jc w:val=\"end\"/>",
            "<w:w w:val=\"150%\"/>",
            "<w:tblW w:w=\"50%\" w:type=\"pct\"/>",
            "<w:start w:val=\"single\"/>",
            "<a:lumMod val=\"62.5%\"/>",
            "<a:hueOff val=\"100\"/>",
            "<a:graphicData uri=\"http://purl.oclc.org/ooxml/drawingml/picture\"/>",
        ];
        let mut package = package(old);
        let before = body(&package);
        package.set_strict(true).unwrap();
        let strict = text(&package);
        for piece in new {
            assert!(strict.contains(piece), "{piece} in {strict}");
        }
        package.set_strict(false).unwrap();
        assert_eq!(body(&package), before);
        assert!(!text(&package).contains("conformance"));
        assert!(!text(&package).contains(STRICT));
    }

    #[test]
    fn slides_charts_and_diagrams_have_signs_behind_shares() {
        let old = "<p:x xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
                   xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
                   xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\">\
                   <p:cTn id=\"5\" spd=\"50000\" accel=\"12500\" dur=\"2000\"/><p:tav tm=\"100000\"/>\
                   <p:tav tm=\"indefinite\"/><p:by x=\"150000\" y=\"-50000\"/>\
                   <p:hsl h=\"7200000\" s=\"0\" l=\"10000\"/><p:cMediaNode vol=\"80000\"/>\
                   <p:restoredTop sz=\"94660\"/><c:gapWidth val=\"150\"/><c:overlap val=\"-27\"/>\
                   <c:firstSliceAng val=\"90\"/><dgm:prSet custAng=\"900000\" custScaleX=\"120000\"/></p:x>";
        let new = [
            "spd=\"50%\" accel=\"12.5%\" dur=\"2000\"",
            "tm=\"100%\"",
            "tm=\"indefinite\"",
            "x=\"150%\" y=\"-50%\"",
            "h=\"7200000\" s=\"0%\" l=\"10%\"",
            "vol=\"80%\"",
            "sz=\"94.66%\"",
            "<c:gapWidth val=\"150%\"/>",
            "<c:overlap val=\"-27%\"/>",
            "<c:firstSliceAng val=\"90\"/>",
            "custAng=\"900000\" custScaleX=\"120%\"",
        ];
        let mut package = package(old);
        let before = body(&package);
        package.set_strict(true).unwrap();
        let strict = text(&package);
        for piece in new {
            assert!(strict.contains(piece), "{piece} in {strict}");
        }
        package.set_strict(false).unwrap();
        assert_eq!(body(&package), before);
    }

    #[test]
    fn one_number_for_many_things_becomes_many() {
        let mut package = package(
            "<w:tblLook w:val=\"04A0\"/><w:cnfStyle w:val=\"100000000000\"/>\
             <w:documentProtection w:edit=\"forms\" w:cryptProviderType=\"rsaAES\" \
             w:cryptAlgorithmSid=\"14\" w:cryptSpinCount=\"100000\" w:hash=\"aGFzaA==\" \
             w:salt=\"c2FsdA==\"/>",
        );
        package.set_strict(true).unwrap();
        let body = body(&package);
        let look = body.child(Ns::W, "tblLook").unwrap();
        let on = |name: &str| look.attr(name);
        assert_eq!(
            (on("val"), on("firstRow"), on("lastRow")),
            (None, Some("1"), Some("0"))
        );
        assert_eq!((on("firstColumn"), on("noVBand")), (Some("1"), Some("1")));
        let place = body.child(Ns::W, "cnfStyle").unwrap();
        assert_eq!(
            (place.attr("firstRow"), place.attr("lastRow")),
            (Some("1"), Some("0"))
        );
        let protection = body.child(Ns::W, "documentProtection").unwrap();
        let names = protection.attributes.iter().map(|it| it.local.to_string());
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "edit",
                "algorithmName",
                "spinCount",
                "hashValue",
                "saltValue"
            ]
        );
        assert_eq!(protection.attr("algorithmName"), Some("SHA-512"));
    }

    #[test]
    fn a_package_that_has_the_form_is_not_touched() {
        let mut package = package("<w:p/>");
        let before = package.part(MAIN).unwrap().data().unwrap();
        package.set_strict(false).unwrap();
        assert_eq!(package.part(MAIN).unwrap().data().unwrap(), before);
        package.set_strict(true).unwrap();
        let strict = package.part(MAIN).unwrap().data().unwrap();
        package.set_strict(true).unwrap();
        assert_eq!(package.part(MAIN).unwrap().data().unwrap(), strict);
    }
}
