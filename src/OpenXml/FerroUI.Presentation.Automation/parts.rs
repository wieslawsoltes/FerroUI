//! What only some shapes have: adjustments, the crop of a picture, a sound, the ends of a connector,
//! a placeholder, an embedded file.

use crate::powerpoint::{failed, not_found, only_for, out_of_range};
use crate::shapes::{Area, Shape, ShapeOf};
use crate::{common, count, host_object, listed, state, this, Member, PowerPoint, ShapePictureRequest};
use ferroui_drawingml::color::{ColorContext, DrawingColor, TransformKind};
use ferroui_drawingml::fill::RelativeInsets;
use ferroui_drawingml::geometry::{Operand, PresetShape};
use ferroui_drawingml::picture::{PictureEffect, PictureFill};
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_geometry::Point;
use ferroui_openxml::SmallStr;
use ferroui_presentation::edit::{ConnectorEnd, ConnectorKind, MediaFile, MediaPlayback};
use ferroui_presentation::model::{Connection, Media, ObjectInfo, PlaceholderKind, ShapeContent};
use ferroui_visualbasic_host::drawing::{color_number, rgb_of_number, DrawnObject};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::sync::Arc;

/// A part of a shape.
macro_rules! of_shape {
    ($($(#[$meta:meta])* $type:ident $name:literal;)*) => {
        $(
            $(#[$meta])*
            #[derive(Clone)]
            struct $type(Shape);
            host_object!($type, $name, |this, other| this.0.of == other.0.of && this.0.place.is(&other.0.place));

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    self.0.app()
                }

                fn parent(&self) -> Object {
                    Object::new(self.0.clone())
                }
            }
        )*
    };
}
of_shape! {
    /// `Adjustments`: the yellow handles of a shape.
    Adjustments "Adjustments";
    PictureFormat "PictureFormat";
    /// `Crop`: a picture and what is seen of it, each with its own place.
    Crop "Crop";
    MediaFormat "MediaFormat";
    MediaBookmarks "MediaBookmarks";
    ConnectorFormat "ConnectorFormat";
    PlaceholderFormat "PlaceholderFormat";
    ObjectFormat "OLEFormat";
    Verbs "ObjectVerbs";
}

/// `MediaBookmark`
struct Bookmark(Shape, String);
host_object!(Bookmark, "MediaBookmark");

impl Member for Bookmark {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(MediaBookmarks(self.0.clone()))
    }
}

pub(crate) fn adjustments(shape: &Shape) -> Object {
    Object::new(Adjustments(shape.clone()))
}

pub(crate) fn picture(shape: &Shape) -> Outcome<Object> {
    let has_picture = shape.get()?.picture_fill().is_some();
    has_picture.then(|| Object::new(PictureFormat(shape.clone()))).ok_or_else(|| only_for("a picture"))
}

pub(crate) fn media(shape: &Shape) -> Outcome<Object> {
    let object = MediaFormat(shape.clone());
    object.media()?;
    Ok(Object::new(object))
}

pub(crate) fn connector(shape: &Shape) -> Outcome<Object> {
    if !shape.is_connector()? {
        return Err(only_for("a connector"));
    }
    Ok(Object::new(ConnectorFormat(shape.clone())))
}

pub(crate) fn placeholder(shape: &Shape) -> Outcome<Object> {
    if matches!(shape.of, ShapeOf::Background) || shape.get()?.placeholder.is_none() {
        return Err(only_for("a placeholder"));
    }
    Ok(Object::new(PlaceholderFormat(shape.clone())))
}

pub(crate) fn object_format(shape: &Shape) -> Outcome<Object> {
    let object = ObjectFormat(shape.clone());
    object.info()?;
    Ok(Object::new(object))
}

/// The name of a value, what it is, and whether it is an angle.
type Adjustment = (SmallStr, f64, bool);

impl Adjustments {
    fn all(&self) -> Outcome<(PresetShape, Vec<Adjustment>)> {
        let Some(Geometry::Preset(form)) = self.0.form()? else { return Err(failed("This shape has no adjustments.")) };
        let definition = form.shape.definition();
        let is_angle = |at: usize| {
            let angles = definition.handles.iter().filter(|handle| handle.is_polar).filter_map(|handle| handle.second);
            angles.into_iter().any(|angle| usize::from(angle.adjust) == at)
        };
        let all = definition.adjusts().enumerate().map(|(at, guide)| {
            let own = form.adjusts.iter().find(|own| *own.0 == *guide.name).map(|own| own.1);
            let usual = if let Operand::Number(usual) = guide.arguments[0] { usual } else { 0.0 };
            (SmallStr::new(&guide.name), own.unwrap_or(usual), is_angle(at))
        });
        Ok((form.shape, all.collect()))
    }

    const fn unit(is_angle: bool) -> f64 {
        if is_angle {
            60_000.0
        } else {
            100_000.0
        }
    }
}

fn add_adjustments(library: &mut Library) {
    fn place(call: &mut Call<'_>, count: usize) -> Outcome<usize> {
        let index = call.long(0)?;
        let at = usize::try_from(index - 1).ok().filter(|at| *at < count);
        at.ok_or_else(|| out_of_range("Adjustments", index, count))
    }
    library.class::<Adjustments>("Adjustments", |class| {
        common(class);
        class
            .get("Count As Long", |_, this| Ok(count(this.all().map_or(0, |all| all.1.len()))))
            .get("Item(Index As Long) As Single", |call, this| {
                let (_, all) = this.all()?;
                let (_, value, is_angle) = &all[place(call, all.len())?];
                Ok(Value::Single((value / Adjustments::unit(*is_angle)) as f32))
            })
            .is_default()
            .set("Item(Index As Long, Value As Single)", |call, this| {
                let (shape, mut all) = this.all()?;
                let at = place(call, all.len())?;
                all[at].1 = (call.number(1)? * Adjustments::unit(all[at].2)).round();
                let adjusts = all.into_iter().map(|own| (own.0, own.1)).collect();
                let geometry = Geometry::Preset(PresetGeometry { shape, adjusts });
                this.0.change_shape(|shape| shape.properties_mut().geometry = Some(geometry))
            });
    });
}

/// A picture and what is seen of it, in points on the sheet: both stand as they are turned.
#[derive(Clone, Copy, Debug)]
struct Cut {
    seen: Area,
    whole: Area,
}

/// Whether nothing is seen of a color.
fn is_clear(color: &DrawingColor) -> bool {
    color.transforms.iter().any(|own| own.kind == TransformKind::Alpha && own.value == 0)
}

impl PictureFormat {
    fn fill(&self) -> Outcome<PictureFill> {
        self.0.get()?.picture_fill().map(|own| PictureFill::clone(own)).ok_or_else(|| only_for("a picture"))
    }

    /// Changes the picture of the shape, which is its content or its fill.
    fn change(&self, change: impl Fn(&mut PictureFill)) -> Outcome<()> {
        self.0.change_shape(|shape| {
            if let ShapeContent::Picture(fill) = &mut shape.content {
                return change(Arc::make_mut(fill));
            }
            if let Some(ferroui_drawingml::fill::Fill::Picture(fill)) = &mut shape.properties_mut().fill {
                change(fill);
            }
        })
    }

    fn cut(&self) -> Outcome<Cut> {
        let (seen, crop) = (self.0.area()?, self.fill()?.crop);
        let part = |own: i32| f64::from(own) / 100_000.0;
        let whole = |size: f64, one: i32, other: i32| {
            let rest = 1.0 - part(one) - part(other);
            if rest > 0.0 {
                size / rest
            } else {
                size
            }
        };
        let (width, height) = (whole(seen.width, crop.left, crop.right), whole(seen.height, crop.top, crop.bottom));
        let (left, top) = (seen.left - part(crop.left) * width, seen.top - part(crop.top) * height);
        Ok(Cut { seen, whole: Area { left, top, width, height } })
    }

    /// Gives the picture and what is seen of it other places.
    fn set_cut(&self, cut: Cut) -> Outcome<()> {
        let Cut { seen, whole } = cut;
        if seen.width <= 0.0 || seen.height <= 0.0 || whole.width <= 0.0 || whole.height <= 0.0 {
            return Err(failed("The specified value is out of range."));
        }
        let part = |distance: f64, size: f64| (distance / size * 100_000.0).round() as i32;
        let crop = RelativeInsets {
            left: part(seen.left - whole.left, whole.width),
            top: part(seen.top - whole.top, whole.height),
            right: part(whole.left + whole.width - seen.left - seen.width, whole.width),
            bottom: part(whole.top + whole.height - seen.top - seen.height, whole.height),
        };
        self.change(|fill| fill.crop = crop)?;
        self.0.set_area(seen)
    }

    /// What is cut off at a side, in points of the picture as it is shown now.
    fn cropped(&self, side: usize) -> Outcome<f64> {
        let Cut { seen, whole } = self.cut()?;
        Ok(match side {
            0 => seen.left - whole.left,
            1 => seen.top - whole.top,
            2 => whole.left + whole.width - seen.left - seen.width,
            _ => whole.top + whole.height - seen.top - seen.height,
        })
    }

    /// Cuts a side. What is seen of the rest stays where it is.
    fn crop(&self, side: usize, points: f64) -> Outcome<()> {
        let (by, mut cut) = (points - self.cropped(side)?, self.cut()?);
        match side {
            0 => (cut.seen.left, cut.seen.width) = (cut.seen.left + by, cut.seen.width - by),
            1 => (cut.seen.top, cut.seen.height) = (cut.seen.top + by, cut.seen.height - by),
            2 => cut.seen.width -= by,
            _ => cut.seen.height -= by,
        }
        self.set_cut(cut)
    }

    /// Brightness and contrast: 0.5 leaves a picture as it is.
    fn light(&self) -> Outcome<(f64, f64)> {
        let found = self.fill()?.blip.effects.iter().find_map(|effect| match effect {
            PictureEffect::Luminance { brightness, contrast } => Some((*brightness, *contrast)),
            _ => None,
        });
        let (brightness, contrast) = found.unwrap_or_default();
        let number = |value: i32| f64::from(value) / 200_000.0 + 0.5;
        Ok((number(brightness), number(contrast)))
    }

    fn set_light(&self, (brightness, contrast): (f64, f64)) -> Outcome<()> {
        let value = |number: f64| ((number.clamp(0.0, 1.0) - 0.5) * 200_000.0).round() as i32;
        let (brightness, contrast) = (value(brightness), value(contrast));
        self.replace(
            |effect| matches!(effect, PictureEffect::Luminance { .. }),
            (brightness != 0 || contrast != 0).then_some(PictureEffect::Luminance { brightness, contrast }),
        )
    }

    /// Puts an effect in the place of others.
    fn replace(&self, is_old: impl Fn(&PictureEffect) -> bool, new: Option<PictureEffect>) -> Outcome<()> {
        self.change(|fill| {
            fill.blip.effects.retain(|effect| !is_old(effect));
            fill.blip.effects.extend(new.clone());
        })
    }

    /// The color that is seen through.
    fn see_through(&self) -> Outcome<Option<DrawingColor>> {
        Ok(self.fill()?.blip.effects.iter().find_map(|effect| match effect {
            PictureEffect::ColorChange { from, to, .. } if is_clear(to) => Some(from.clone()),
            _ => None,
        }))
    }

    fn set_see_through(&self, color: Option<DrawingColor>) -> Outcome<()> {
        let new = color.map(|from| PictureEffect::ColorChange {
            to: from.clone().with(TransformKind::Alpha, 0),
            from,
            uses_alpha: true,
        });
        self.replace(|effect| matches!(effect, PictureEffect::ColorChange { .. }), new)
    }
}

/// The colors of `MsoPictureColorType`.
fn color_type(effects: &[PictureEffect]) -> i32 {
    let find = |effect: &PictureEffect| match effect {
        PictureEffect::Grayscale => Some(2),
        PictureEffect::BlackAndWhite(_) => Some(3),
        PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 } => Some(4),
        _ => None,
    };
    effects.iter().find_map(find).unwrap_or(1)
}

fn add_pictures(library: &mut Library) {
    library.class::<PictureFormat>("PictureFormat", |class| {
        common(class);
        for (side, name) in ["CropLeft", "CropTop", "CropRight", "CropBottom"].into_iter().enumerate() {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                Ok(Value::Single(this::<PictureFormat>(call)?.cropped(side)? as f32))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let points = call.number(0)?;
                this::<PictureFormat>(call)?.crop(side, points).map(|()| Value::Empty)
            });
        }
        for (name, is_contrast) in [("Brightness", false), ("Contrast", true)] {
            let changed = move |light: (f64, f64), value: f64| {
                if is_contrast {
                    (light.0, value)
                } else {
                    (value, light.1)
                }
            };
            let of = move |light: (f64, f64)| if is_contrast { light.1 } else { light.0 };
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                Ok(Value::Single(of(this::<PictureFormat>(call)?.light()?) as f32))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let value = call.number(0)?;
                let this = this::<PictureFormat>(call)?;
                this.set_light(changed(this.light()?, value)).map(|()| Value::Empty)
            });
            class.member(CallKind::Method, format!("Increment{name}(Increment As Single)"), move |call| {
                let by = call.number(0)?;
                let this = this::<PictureFormat>(call)?;
                let light = this.light()?;
                this.set_light(changed(light, of(light) + by)).map(|()| Value::Empty)
            });
        }
        class
            .get("ColorType As MsoPictureColorType", |_, this| Ok(Value::Long(color_type(&this.fill()?.blip.effects))))
            .set("ColorType(Value As MsoPictureColorType)", |call, this| {
                let new = match call.long(0)? {
                    1 => None,
                    2 => Some(PictureEffect::Grayscale),
                    3 => Some(PictureEffect::BlackAndWhite(50_000)),
                    4 => Some(PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 }),
                    _ => return Err(Fault::argument()),
                };
                let is_light = matches!(new, Some(PictureEffect::Luminance { .. }));
                let is_old = |effect: &PictureEffect| match effect {
                    PictureEffect::Grayscale | PictureEffect::BlackAndWhite(_) => true,
                    // The brightness that the user chose stays, if the new type is not one itself.
                    PictureEffect::Luminance { brightness, contrast } => {
                        is_light || (*brightness, *contrast) == (70_000, -70_000)
                    }
                    _ => false,
                };
                this.replace(is_old, new)
            })
            .get("TransparentBackground As MsoTriState", |_, this| Ok(state(this.see_through()?.is_some())))
            .set("TransparentBackground(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                let old = this.see_through()?;
                this.set_see_through(is_on.then(|| old.unwrap_or_else(|| DrawingColor::rgb(0xFF_FFFF))))
            })
            .get("TransparencyColor As MsoRGBType", |_, this| {
                let color = this.see_through()?.unwrap_or_else(|| DrawingColor::rgb(0xFF_FFFF));
                let (theme, map) = DrawnObject::theme(&this.0)?;
                let seen = color.resolve(&ColorContext { scheme: &theme.colors, map: &map, placeholder: None });
                Ok(Value::Long(color_number(seen.to_color().to_uint32() & 0xFF_FFFF)))
            })
            .set("TransparencyColor(Value As MsoRGBType)", |call, this| {
                this.set_see_through(Some(DrawingColor::rgb(rgb_of_number(call.long(0)?))))
            })
            .get("Crop As Crop", |_, this| Ok(Object::new(Crop(this.0.clone())).into()));
    });
    library.class::<Crop>("Crop", |class| {
        common(class);
        add_crop(class);
    });
}

fn add_crop(class: &mut ClassBuilder<'_, Crop>) {
    /// Reads and changes a number of a cut.
    type Part = (&'static str, fn(&Cut) -> f64, fn(&mut Cut, f64));
    fn middle(area: &Area) -> (f64, f64) {
        (area.left + area.width / 2.0, area.top + area.height / 2.0)
    }
    /// Another size around the same middle.
    fn resize(area: &mut Area, width: f64, height: f64) {
        let (x, y) = middle(area);
        *area = Area { left: x - width / 2.0, top: y - height / 2.0, width, height };
    }
    let parts: [Part; 8] = [
        ("ShapeLeft", |cut| cut.seen.left, |cut, to| cut.seen.left = to),
        ("ShapeTop", |cut| cut.seen.top, |cut, to| cut.seen.top = to),
        ("ShapeWidth", |cut| cut.seen.width, |cut, to| cut.seen.width = to),
        ("ShapeHeight", |cut| cut.seen.height, |cut, to| cut.seen.height = to),
        (
            "PictureWidth",
            |cut| cut.whole.width,
            |cut, to| {
                let height = cut.whole.height;
                resize(&mut cut.whole, to, height);
            },
        ),
        (
            "PictureHeight",
            |cut| cut.whole.height,
            |cut, to| {
                let width = cut.whole.width;
                resize(&mut cut.whole, width, to);
            },
        ),
        (
            "PictureOffsetX",
            |cut| middle(&cut.whole).0 - middle(&cut.seen).0,
            |cut, to| {
                cut.whole.left = middle(&cut.seen).0 + to - cut.whole.width / 2.0;
            },
        ),
        (
            "PictureOffsetY",
            |cut| middle(&cut.whole).1 - middle(&cut.seen).1,
            |cut, to| {
                cut.whole.top = middle(&cut.seen).1 + to - cut.whole.height / 2.0;
            },
        ),
    ];
    for (name, read, write) in parts {
        class.member(CallKind::Get, format!("{name} As Single"), move |call| {
            Ok(Value::Single(read(&PictureFormat(this::<Crop>(call)?.0.clone()).cut()?) as f32))
        });
        class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
            let value = call.number(0)?;
            let picture = PictureFormat(this::<Crop>(call)?.0.clone());
            let mut cut = picture.cut()?;
            write(&mut cut, value);
            picture.set_cut(cut).map(|()| Value::Empty)
        });
    }
}

impl MediaFormat {
    fn media(&self) -> Outcome<Media> {
        self.0.get()?.media().ok_or_else(|| only_for("a media object"))
    }

    fn playback(&self) -> Outcome<MediaPlayback> {
        self.0.edit(|editor| editor.media_playback())?.ok_or_else(|| only_for("a media object"))
    }

    fn change(&self, change: impl Fn(&mut MediaPlayback)) -> Outcome<()> {
        self.0.edit(|editor| editor.change_media_playback("Macro", change)).map(drop)
    }

    /// The length of the file in milliseconds, where the application can tell it.
    fn length(&self) -> Outcome<f64> {
        let (place, media) = (&self.0.place, self.media()?);
        let sheet = place.get()?;
        let data = place.deck.read(|document| {
            let uri = media.embedded.as_deref().and_then(|own| sheet.resolve(own))?;
            document.package().part(&uri)?.data().ok()
        })?;
        Ok(data.and_then(|data| self.0.app().host().media_length(&data)).unwrap_or(0.0))
    }

    fn end(&self) -> Outcome<f64> {
        Ok((self.length()? - self.playback()?.cut.end).max(0.0))
    }
}

/// The file of a sound or of a video for the editor.
pub(crate) fn media_file(app: &PowerPoint, path: &str, data: Arc<[u8]>) -> Option<MediaFile> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    app.host().media_file(data, &extension)
}

fn add_media(library: &mut Library) {
    fn milliseconds(value: f64) -> Value {
        Value::Long(value.round().clamp(0.0, f64::from(i32::MAX)) as i32)
    }
    library.class::<MediaFormat>("MediaFormat", |class| {
        common(class);
        class
            .get("Volume As Single", |_, this| Ok(Value::Single(this.playback()?.volume as f32)))
            .set("Volume(Value As Single)", |call, this| {
                let volume = call.number(0)?;
                if !(0.0..=1.0).contains(&volume) {
                    return Err(failed("MediaFormat.Volume : The specified value is out of range."));
                }
                this.change(|own| own.volume = volume)
            })
            .get("Muted As Boolean", |_, this| Ok(Value::Boolean(this.playback()?.is_mute)))
            .set("Muted(Value As Boolean)", |call, this| {
                let is_mute = call.flag(0)?;
                this.change(|own| own.is_mute = is_mute)
            })
            .get("Length As Long", |_, this| Ok(milliseconds(this.length()?)))
            .get("StartPoint As Long", |_, this| Ok(milliseconds(this.playback()?.cut.start)))
            .set("StartPoint(Value As Long)", |call, this| {
                let start = f64::from(call.long(0)?.max(0));
                this.change(|own| own.cut.start = start)
            })
            .get("EndPoint As Long", |_, this| Ok(milliseconds(this.end()?)))
            .set("EndPoint(Value As Long)", |call, this| {
                let end = (this.length()? - f64::from(call.long(0)?)).max(0.0);
                this.change(|own| own.cut.end = end)
            })
            .get("FadeInDuration As Long", |_, this| Ok(milliseconds(this.playback()?.cut.fade_in)))
            .set("FadeInDuration(Value As Long)", |call, this| {
                let time = f64::from(call.long(0)?.max(0));
                this.change(|own| own.cut.fade_in = time)
            })
            .get("FadeOutDuration As Long", |_, this| Ok(milliseconds(this.playback()?.cut.fade_out)))
            .set("FadeOutDuration(Value As Long)", |call, this| {
                let time = f64::from(call.long(0)?.max(0));
                this.change(|own| own.cut.fade_out = time)
            })
            .get("IsEmbedded As Boolean", |_, this| Ok(Value::Boolean(this.media()?.embedded.is_some())))
            .get("IsLinked As Boolean", |_, this| Ok(Value::Boolean(this.media()?.embedded.is_none())))
            .get("MediaBookmarks As MediaBookmarks", |_, this| Ok(Object::new(MediaBookmarks(this.0.clone())).into()));
    });
    library.class::<MediaBookmarks>("MediaBookmarks", |class| {
        fn all(this: &MediaBookmarks) -> Outcome<Vec<String>> {
            Ok(MediaFormat(this.0.clone()).media()?.bookmarks.into_iter().map(|own| own.name).collect())
        }
        common(class);
        class
            .function("Item(Index As Long) As MediaBookmark", |call, this| {
                let (index, names) = (call.long(0)?, all(this)?);
                let name = usize::try_from(index - 1).ok().and_then(|at| names.get(at).cloned());
                let name = name.ok_or_else(|| out_of_range("MediaBookmarks", index, names.len()))?;
                Ok(Object::new(Bookmark(this.0.clone(), name)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(all(this)?.len())))
            .function("Add(Position As Long, Name As String) As MediaBookmark", |call, this| {
                let (time, name) = (f64::from(call.long(0)?), call.string(1)?);
                if !this.0.edit(|editor| editor.add_bookmark(&name, time))? {
                    return Err(failed(
                        "MediaBookmarks.Add : Invalid request.  There is a bookmark like this already.",
                    ));
                }
                Ok(Object::new(Bookmark(this.0.clone(), name)).into())
            })
            .items(|_, this| {
                let one = |name| Object::new(Bookmark(this.0.clone(), name)).into();
                Ok(listed(all(this)?.into_iter().map(one).collect()))
            });
    });
    library.class::<Bookmark>("MediaBookmark", |class| {
        common(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.1)))
            .get("Position As Long", |_, this| {
                let all = MediaFormat(this.0.clone()).media()?.bookmarks;
                let own = all.into_iter().find(|own| own.name == this.1);
                Ok(milliseconds(own.ok_or_else(|| not_found("MediaBookmarks", &this.1))?.time))
            })
            .method("Delete", |_, this| this.0.edit(|editor| editor.remove_bookmark(&this.1)).map(drop));
    });
}

/// The places of a shape that connectors can hold on to, in pixels on the sheet.
pub(crate) fn sites(shape: &Shape) -> Outcome<Vec<Point>> {
    shape.laid(|laid| {
        let matrix = laid.to_sheet();
        laid.geometry.connections.iter().map(|site| site.position * matrix).collect()
    })
}

impl ConnectorFormat {
    fn end(&self, is_end: bool) -> Outcome<Option<Connection>> {
        Ok(self.0.get()?.connections()[usize::from(is_end)])
    }

    fn attached(&self, is_end: bool) -> Outcome<Connection> {
        self.end(is_end)?.ok_or_else(|| failed("ConnectorFormat (unknown member) : The end is not connected."))
    }

    fn connect(&self, call: &mut Call<'_>, is_end: bool) -> Outcome<()> {
        let (shape, site) = (crate::links::shape_argument(call, 0)?, call.long(1)?);
        let all = sites(&shape)?;
        let at = usize::try_from(site - 1).ok().filter(|at| *at < all.len());
        let at = at.ok_or_else(|| out_of_range("ConnectionSites", site, all.len()))?;
        let connection = Connection { shape: shape.id()?, site: at as u32 };
        self.move_end(is_end, ConnectorEnd { point: all[at], connection: Some(connection) })
    }

    fn disconnect(&self, is_end: bool) -> Outcome<()> {
        let at = |laid: &ferroui_presentation::render::LaidShape| {
            let size = laid.size();
            let corner = if is_end { Point::new(size.width, size.height) } else { Point::new(0.0, 0.0) };
            corner * laid.to_sheet()
        };
        self.move_end(is_end, ConnectorEnd { point: self.0.laid(at)?, connection: None })
    }

    fn move_end(&self, is_end: bool, end: ConnectorEnd) -> Outcome<()> {
        let id = self.0.id()?;
        self.0.edit(|editor| editor.move_connector_end(id, is_end, end)).map(drop)
    }
}

fn add_connectors(library: &mut Library) {
    library.class::<ConnectorFormat>("ConnectorFormat", |class| {
        common(class);
        class
            .get("Type As MsoConnectorType", |_, this| {
                let Some(Geometry::Preset(form)) = this.0.form()? else { return Ok(Value::Long(crate::MIXED)) };
                Ok(Value::Long(match form.shape.name() {
                    name if name.starts_with("bent") => 2,
                    name if name.starts_with("curved") => 3,
                    _ => 1,
                }))
            })
            .set("Type(Value As MsoConnectorType)", |call, this| {
                let kind = match call.long(0)? {
                    1 => ConnectorKind::Straight,
                    2 => ConnectorKind::Elbow,
                    3 => ConnectorKind::Curved,
                    _ => return Err(Fault::argument()),
                };
                this.0.edit(|editor| editor.set_connector_kind(kind)).map(drop)
            })
            .method("BeginConnect(ConnectedShape As Shape, ConnectionSite As Long)", |call, this| {
                this.connect(call, false)
            })
            .method("EndConnect(ConnectedShape As Shape, ConnectionSite As Long)", |call, this| {
                this.connect(call, true)
            })
            .method("BeginDisconnect", |_, this| this.disconnect(false))
            .method("EndDisconnect", |_, this| this.disconnect(true));
        for (name, is_end) in [("Begin", false), ("End", true)] {
            fn own<'a>(call: &'a Call<'_>) -> Outcome<&'a ConnectorFormat> {
                this::<ConnectorFormat>(call)
            }
            class.member(CallKind::Get, format!("{name}Connected As MsoTriState"), move |call| {
                Ok(state(own(call)?.end(is_end)?.is_some()))
            });
            class.member(CallKind::Get, format!("{name}ConnectedShape As Shape"), move |call| {
                let this = own(call)?;
                Ok(Object::new(Shape::new(&this.0.place, this.attached(is_end)?.shape)).into())
            });
            class.member(CallKind::Get, format!("{name}ConnectionSite As Long"), move |call| {
                Ok(Value::Long(own(call)?.attached(is_end)?.site as i32 + 1))
            });
        }
    });
}

/// The placeholder that a number of `PpPlaceholderType` stands for, and whether its text is vertical.
pub(crate) fn placeholder_kind(number: i32) -> Option<(PlaceholderKind, bool)> {
    use PlaceholderKind as Kind;
    Some(match number {
        1 => (Kind::Title, false),
        2 => (Kind::Body, false),
        3 => (Kind::CenteredTitle, false),
        4 => (Kind::Subtitle, false),
        5 => (Kind::Title, true),
        6 => (Kind::Body, true),
        7 => (Kind::Object, false),
        8 => (Kind::Chart, false),
        9 => (Kind::ClipArt, false),
        10 => (Kind::Media, false),
        11 => (Kind::Diagram, false),
        12 => (Kind::Table, false),
        13 => (Kind::SlideNumber, false),
        14 => (Kind::Header, false),
        15 => (Kind::Footer, false),
        16 => (Kind::Date, false),
        17 => (Kind::Object, true),
        18 => (Kind::Picture, false),
        _ => return None,
    })
}

fn number_of_placeholder(kind: PlaceholderKind, is_vertical: bool) -> i32 {
    let find = |is_vertical| (1..=18).find(|number| placeholder_kind(*number) == Some((kind, is_vertical)));
    // The picture of a slide on a page of notes has no number of its own.
    find(is_vertical).or_else(|| find(false)).unwrap_or(7)
}

/// The number of `MsoShapeType` for what is in a shape.
fn contained(shape: &Shape) -> Outcome<i32> {
    Ok(match &shape.get()?.content {
        ShapeContent::Shape => 1,
        ShapeContent::Connector => 9,
        ShapeContent::Picture(_) if shape.get()?.media().is_some() => 16,
        ShapeContent::Picture(_) => 13,
        ShapeContent::Group(_) => 6,
        ShapeContent::Table(_) => 19,
        ShapeContent::Chart { .. } => 3,
        ShapeContent::Diagram(_) => 24,
        ShapeContent::Object { .. } => 7,
        _ => 1,
    })
}

fn add_placeholders(library: &mut Library) {
    library.class::<PlaceholderFormat>("PlaceholderFormat", |class| {
        common(class);
        class
            .get("Type As PpPlaceholderType", |_, this| {
                let shape = this.0.get()?;
                let own = shape.placeholder.as_ref().ok_or_else(|| only_for("a placeholder"))?;
                Ok(Value::Long(number_of_placeholder(own.kind, own.is_vertical)))
            })
            .get("ContainedType As MsoShapeType", |_, this| Ok(Value::Long(contained(&this.0)?)))
            .get("Name As String", |_, this| Ok(Value::text(this.0.get()?.name.to_string())))
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change_shape(|shape| shape.name = name.as_str().into())
            });
    });
}

impl ObjectFormat {
    fn info(&self) -> Outcome<ObjectInfo> {
        self.0.edit(|editor| editor.object())?.ok_or_else(|| only_for("an OLE object"))
    }

    fn open(&self) -> Outcome<()> {
        let (place, id) = (&self.0.place, self.0.id()?);
        place.deck.deck.open_object(place.slide()?, id).map_err(failed)
    }
}

/// What can be done with an embedded file.
const VERBS: [&str; 2] = ["Edit", "Open"];

fn add_objects(library: &mut Library) {
    library.class::<ObjectFormat>("OLEFormat", |class| {
        common(class);
        class
            .get("ProgID As String", |_, this| Ok(Value::text(this.info()?.program.to_string())))
            .get("ObjectVerbs As ObjectVerbs", |_, this| Ok(Object::new(Verbs(this.0.clone())).into()))
            .get("Object As Object", |_, _| {
                Err(failed("OLEFormat.Object : The program of the object cannot be used by macros here."))
            })
            .method("Activate", |_, this| this.open())
            .method("DoVerb([Index As Long])", |_, this| this.open())
            .get("FollowColors As PpFollowColors", |_, _| Ok(Value::Long(0)))
            .set("FollowColors(Value As PpFollowColors)", |_, _| Ok(()));
    });
    library.class::<Verbs>("ObjectVerbs", |class| {
        common(class);
        class
            .function("Item(Index As Long) As String", |call, _| {
                let index = call.long(0)?;
                let verb = usize::try_from(index - 1).ok().and_then(|at| VERBS.get(at));
                Ok(Value::text(*verb.ok_or_else(|| out_of_range("ObjectVerbs", index, VERBS.len()))?))
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(count(VERBS.len())))
            .items(|_, _| Ok(listed(VERBS.iter().map(|verb| Value::text(*verb)).collect())));
    });
}

/// `Shape.Export`
pub(crate) fn export(call: &mut Call<'_>, shape: &Shape) -> Outcome<()> {
    let path = call.string(0)?;
    let filter = match call.long(1)? {
        0 => "GIF",
        1 => "JPG",
        2 => "PNG",
        3 => "BMP",
        4 => "WMF",
        5 => "EMF",
        _ => return Err(Fault::argument()),
    };
    let size = |value: i32| u32::try_from(value).ok().filter(|size| *size > 0);
    let (width, height) = (size(call.long_or(2, 0)?), size(call.long_or(3, 0)?));
    let request = ShapePictureRequest {
        path,
        filter: filter.to_owned(),
        sheet: shape.place.view()?,
        shape: shape.id()?,
        size: width.zip(height),
    };
    shape.place.deck.deck.export_shape(&request).map_err(failed)
}

pub(crate) fn add(library: &mut Library) {
    add_adjustments(library);
    add_pictures(library);
    add_media(library);
    add_connectors(library);
    add_placeholders(library);
    add_objects(library);
}
