//! Named styles: `Styles` and `Style`.

use crate::excel::failed;
use crate::format::{self, Formatted, HasFormat};
use crate::range::Range;
use crate::{listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::edit::built_in_styles;
use ferroui_spreadsheet_core::style::{NamedStyle, StyleParts};
use ferroui_spreadsheet_core::{CellStyle, Palette, StyleChange};
use ferroui_visualbasic_runtime::{Call, CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// `Workbook.Styles`
pub(crate) struct Styles {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
}

impl HostObject for Styles {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Styles")
    }
}

/// `Style`
#[derive(Clone)]
pub(crate) struct Style {
    excel: Excel,
    book: Rc<dyn Book>,
    name: Arc<str>,
}

impl HostObject for Style {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Style")
    }
}

impl Styles {
    /// The styles of the workbook and those of Excel that it has not used yet.
    fn names(&self) -> Outcome<Vec<Arc<str>>> {
        self.excel.read(&self.book, |workbook| {
            let named = &workbook.styles.named;
            let mut names: Vec<Arc<str>> = named.iter().map(|style| style.name.clone()).collect();
            if let Some(normal) = named.first() {
                names.extend(built_in_styles(&normal.style).into_iter().map(|(_, style)| style.name));
            }
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup();
            names
        })
    }

    fn style(&self, name: Arc<str>) -> Value {
        Object::new(Style::new(&self.excel, &self.book, name)).into()
    }
}

impl Style {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>, name: Arc<str>) -> Self {
        Self { excel: excel.clone(), book: book.clone(), name }
    }

    pub(crate) fn name(&self) -> Arc<str> {
        self.name.clone()
    }

    fn read(&self) -> Outcome<NamedStyle> {
        self.excel.read(&self.book, |workbook| workbook.named_style(&self.name))?.ok_or_else(|| Fault::error(424))
    }

    fn write(&self, change: impl FnOnce(&mut CellStyle, &mut StyleParts)) -> Outcome<()> {
        let NamedStyle { mut style, mut parts, .. } = self.read()?;
        change(&mut style, &mut parts);
        self.excel.change(&self.book, |workbook| workbook.set_named_style(Some(&self.name), &self.name, style, parts))
    }
}

impl Formatted for Style {
    fn excel(&self) -> &Excel {
        &self.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        Ok(vec![Arc::new(self.read()?.style)])
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.excel.read(&self.book, |workbook| workbook.palette.clone())
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        self.write(|style, _| change.apply(style))
    }

    fn theme_fonts(&self) -> Outcome<(Arc<str>, Arc<str>)> {
        self.excel.read(&self.book, |workbook| workbook.theme_fonts.clone())
    }
}

impl HasFormat for Style {
    fn formatted(&self) -> Rc<dyn Formatted> {
        Rc::new(self.clone())
    }
}

fn this(call: &Call<'_>) -> Outcome<Style> {
    let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
    this.downcast::<Style>().cloned().ok_or_else(|| Fault::error(438))
}

/// A part of a style that it sets or leaves as it is.
type Part = (&'static str, fn(&mut StyleParts) -> &mut bool);

const PARTS: [Part; 6] = [
    ("IncludeNumber", |parts| &mut parts.number_format),
    ("IncludeFont", |parts| &mut parts.font),
    ("IncludePatterns", |parts| &mut parts.fill),
    ("IncludeBorder", |parts| &mut parts.borders),
    ("IncludeAlignment", |parts| &mut parts.alignment),
    ("IncludeProtection", |parts| &mut parts.protection),
];

pub(crate) fn add(library: &mut Library) {
    library.class::<Styles>("Styles", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.names()?.len() as i32)))
            .get("Item(Index) As Style", |call, this| {
                let names = this.names()?;
                let at = place_of(call, 0, names.len(), |at| names[at].to_string())?;
                Ok(this.style(names[at].clone()))
            })
            .is_default()
            .function("Add(Name As String, [BasedOn]) As Style", |call, this| {
                let name = call.string(0)?;
                let based = match call.argument(1) {
                    Value::Object(Some(object)) => object.downcast::<Range>().cloned(),
                    _ => None,
                };
                let style = match based {
                    Some(range) => range.formatted().styles()?.first().map(|style| CellStyle::clone(style)),
                    None => this.excel.read(&this.book, |workbook| workbook.named_style("Normal"))?.map(|normal| normal.style),
                };
                let style = style.unwrap_or_default();
                this.excel.change(&this.book, |workbook| workbook.set_named_style(None, &name, style, StyleParts::default()))?;
                Ok(this.style(name.trim().into()))
            })
            .function("Merge(Workbook As Any) As Variant", |call, this| {
                let object = call.object(0)?;
                let from = object.downcast::<crate::workbook::WorkbookObject>().ok_or_else(Fault::mismatch)?;
                let named = this.excel.read(&from.book, |workbook| workbook.styles.named.clone())?;
                this.excel.change(&this.book, |workbook| {
                    for own in named.iter() {
                        let old = workbook.styles.named.iter().any(|known| known.name == own.name).then_some(&*own.name);
                        workbook.set_named_style(old, &own.name, own.style.clone(), own.parts)?;
                    }
                    Ok(())
                })?;
                Ok(Value::TRUE)
            })
            .items(|_, this| Ok(listed(this.names()?.into_iter().map(|name| this.style(name)).collect())));
    });
    library.class::<Style>("Style", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        format::add_formats(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.name)))
            .is_default()
            .get("NameLocal As String", |_, this| Ok(Value::text(&*this.name)))
            .get("Value As String", |_, this| Ok(Value::text(&*this.name)))
            .get("BuiltIn As Boolean", |_, this| Ok(Value::Boolean(this.read()?.built_in.is_some())))
            .function("Delete As Variant", |_, this| {
                let is_known =
                    this.excel.read(&this.book, |workbook| workbook.styles.named.iter().any(|style| style.name == this.name))?;
                if !is_known {
                    return Err(failed("Delete method of Style class failed"));
                }
                this.excel.change(&this.book, |workbook| workbook.remove_named_style(&this.name))?;
                Ok(Value::TRUE)
            });
        for (name, part) in PARTS {
            class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
                Ok(Value::Boolean(*part(&mut this(call)?.read()?.parts)))
            });
            class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
                let is_set = call.flag(0)?;
                this(call)?.write(|_, parts| *part(parts) = is_set)?;
                Ok(Value::Empty)
            });
        }
    });
}
