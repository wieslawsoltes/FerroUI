//! The pictures of embedded objects and of controls in files of PowerPoint 2007. They are not with
//! the object but in a second drawing of the slide, in VML.

use super::{Shape, ShapeContent, Sheet};
use ferroui_drawingml::fill::RelativeInsets;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::{rel, resolve_target, Element, Ns, Package, SmallStr};
use std::sync::Arc;

/// A picture in a VML drawing.
#[derive(Clone, Debug, Default, PartialEq)]
struct LegacyPicture {
    /// Both names that a shape can have: `id` and `o:spid`.
    names: [String; 2],
    /// Its relationship of the drawing.
    image: String,
    crop: RelativeInsets,
    bounds: Option<EmuRect>,
}

/// The tags of a text with their attributes. A VML drawing is often no well-formed XML, as Office
/// puts conditions between its elements.
fn tags(text: &str) -> impl Iterator<Item = (&str, Vec<(&str, &str)>)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        rest = &rest[rest.find('<')? + 1..];
        let end = rest.find(|character: char| character.is_whitespace() || matches!(character, '>' | '/'))?;
        let name = match end {
            // The end of an element, with its name after the slash.
            0 => &rest[..=rest.find('>')?],
            end => &rest[..end],
        };
        rest = &rest[end..];
        let mut attributes = Vec::new();
        loop {
            rest = rest.trim_start();
            let Some(stop) = rest.find(['=', '>', '<']) else { break };
            if !rest[stop..].starts_with('=') {
                break;
            }
            let value = rest[stop + 1..].trim_start();
            let Some(quote) = value.chars().next().filter(|quote| matches!(quote, '"' | '\'')) else { break };
            let Some(end) = value[1..].find(quote) else { break };
            attributes.push((rest[..stop].trim(), &value[1..=end]));
            rest = &value[end + 2..];
        }
        Some((name, attributes))
    })
}

/// A length of a style in EMU. One without a unit is in pixels.
fn length(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.trim_end_matches(|character: char| character.is_ascii_alphabetic());
    let factor = match &text[digits.len()..] {
        "pt" => 12_700.0,
        "in" => 914_400.0,
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "pc" => 152_400.0,
        _ => 9_525.0,
    };
    Some((digits.parse::<f64>().ok()? * factor).round() as i64)
}

/// A part of a side in thousandths of a percent: a fraction, or 65,536ths of one with an `f`.
fn fraction(text: &str) -> Option<i32> {
    let value = match text.strip_suffix('f') {
        Some(parts) => parts.parse::<f64>().ok()? / 65_536.0,
        None => text.parse().ok()?,
    };
    Some((value * 100_000.0).round() as i32)
}

fn read(text: &str) -> Vec<LegacyPicture> {
    let mut pictures = Vec::new();
    let mut shape = LegacyPicture::default();
    for (name, attributes) in tags(text) {
        let find = |name: &str| attributes.iter().find(|(known, _)| *known == name).map(|(_, value)| *value);
        match name {
            "v:shape" | "v:rect" => {
                let names = ["id", "o:spid"].map(|name| find(name).unwrap_or_default().to_owned());
                let style = find("style").unwrap_or_default();
                let place = |name: &str| {
                    let mut parts = style.split(';').filter_map(|part| part.split_once(':'));
                    parts.find(|(known, _)| known.trim() == name).and_then(|(_, value)| length(value))
                };
                let bounds = || {
                    let (width, height) = (place("width")?, place("height")?);
                    Some(EmuRect::new(place("left").unwrap_or(0), place("top").unwrap_or(0), width, height))
                };
                shape = LegacyPicture { names, bounds: bounds(), ..LegacyPicture::default() };
            }
            "v:imagedata" => {
                let Some(image) = find("o:relid").or_else(|| find("r:id")) else { continue };
                let crop = |name: &str| find(name).and_then(fraction).unwrap_or(0);
                let crop = RelativeInsets {
                    left: crop("cropleft"),
                    top: crop("croptop"),
                    right: crop("cropright"),
                    bottom: crop("cropbottom"),
                };
                pictures.push(LegacyPicture { image: image.to_owned(), crop, ..shape.clone() });
            }
            _ => {}
        }
    }
    pictures
}

/// The VML drawings of a sheet.
struct Drawings<'a> {
    package: &'a Package,
    /// The pictures with the part they are in.
    pictures: Vec<(String, LegacyPicture)>,
}

impl<'a> Drawings<'a> {
    fn new(sheet: &Sheet, package: &'a Package) -> Self {
        let mut pictures = Vec::new();
        for relationship in sheet.relationships.iter().filter(|known| known.rel_type == rel::VML_DRAWING) {
            let uri = resolve_target(&sheet.uri, &relationship.target);
            let Some(data) = package.part(&uri).and_then(|part| part.data().ok()) else { continue };
            let text = String::from_utf8_lossy(&data);
            pictures.extend(read(&text).into_iter().map(|picture| (uri.clone(), picture)));
        }
        Self { package, pictures }
    }

    /// The picture that an object or a control names. A control can leave out the letters before its
    /// number.
    fn find(&self, name: &str) -> Option<(&LegacyPicture, String)> {
        let is_it = |known: &String| {
            known == name || known.strip_prefix("_x0000_s").is_some_and(|number| !number.is_empty() && number == name)
        };
        let (uri, picture) = self.pictures.iter().find(|(_, picture)| picture.names.iter().any(is_it))?;
        let relationship = self.package.rels(uri).get(&picture.image).filter(|image| !image.external)?;
        Some((picture, resolve_target(uri, &relationship.target)))
    }
}

/// The picture of an object, with a relationship of the sheet.
fn picture_of(sheet: &mut Sheet, picture: &LegacyPicture, image: &str, bounds: EmuRect) -> Shape {
    let blip = Blip { embed: Some(sheet.relate(rel::IMAGE, image)), ..Blip::default() };
    let mut shape = Shape::picture(blip.clone(), bounds);
    let fill = PictureFill { crop: picture.crop, ..PictureFill::stretched(blip) };
    shape.content = ShapeContent::Picture(Arc::new(fill));
    shape
}

/// Gives the objects of a sheet their pictures in the newer form, in which they can be copied and
/// saved with the object, and finds those of its controls.
pub(super) fn load(sheet: &mut Sheet, package: &Package) {
    let controls: Vec<Element> = sheet.control_elements().cloned().collect();
    let mut objects = Vec::new();
    sheet.visit(&mut |shape| {
        if let ShapeContent::Object { element, picture: None } = &shape.content {
            let name = element.attr("spid").map(SmallStr::new);
            let bounds = shape.properties.transform.map(|transform| transform.bounds).unwrap_or_default();
            objects.extend(name.map(|name| (shape.id, name, bounds)));
        }
    });
    if objects.is_empty() && controls.is_empty() {
        return;
    }
    let drawings = Drawings::new(sheet, package);
    for (id, name, bounds) in objects {
        let Some((picture, image)) = drawings.find(&name) else { continue };
        let picture = picture_of(sheet, picture, &image, bounds);
        sheet.change_shape(id, |shape| {
            let ShapeContent::Object { element, picture: known } = &mut shape.content else { return };
            let element = Arc::make_mut(element);
            element.remove_attr(Ns::NONE, "spid");
            element.push(picture.write());
            *known = Some(Arc::new(picture));
        });
    }
    let mut pictures = Vec::new();
    for control in &controls {
        let mut own = None;
        control.visit(&mut |element| {
            if element.local == "pic" {
                own = Shape::read(element);
            }
        });
        let old = || {
            let (picture, image) = drawings.find(control.attr("spid")?)?;
            Some(picture_of(sheet, picture, &image, picture.bounds?))
        };
        if let Some(mut picture) = own.or_else(old) {
            picture.id = pictures.len() as u32 + 1;
            pictures.push(Arc::new(picture));
        }
    }
    sheet.controls = pictures;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_read_from_text_that_is_no_xml() {
        let text = r##"<xml xmlns:v="urn:v"><v:shapetype id="_x0000_t75" path="m,l,21600r" /><v:shape id="Player1"
 o:spid="_x0000_s2053" type="#_x0000_t75" style='position:absolute;left:309pt;top:1in;width:96;height:266.5pt'
 stroked="f"><![if gte mso 9]><v:imagedata o:relid="rId1" o:title="" cropleft="32768f"/><![endif]></v:shape>
 <v:shape id="_x0000_s7"/><v:imagedata o:relid="rId2" croptop=".25" o:title="a > b"/></xml>"##;
        let read = read(text);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].names, ["Player1", "_x0000_s2053"]);
        assert_eq!(read[0].image, "rId1");
        assert_eq!(read[0].crop.left, 50_000);
        assert_eq!(read[0].bounds, Some(EmuRect::new(309 * 12_700, 914_400, 914_400, 3_384_550)));
        assert_eq!(
            (read[1].names[0].as_str(), read[1].image.as_str(), read[1].crop.top),
            ("_x0000_s7", "rId2", 25_000)
        );
        assert_eq!(read[1].bounds, None);
        for broken in ["<", "<v:shape", "<v:shape id", "<v:shape id=", "<v:shape id='", "</", "<a =", "<é b='"] {
            assert!(super::read(broken).is_empty(), "{broken}");
        }
    }
}
