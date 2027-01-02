//! A text or a picture behind the text of all pages.

use super::background::PictureField;
use super::form::{above, column, grid, heading, pile, row, Form};
use super::preview::Preview;
use super::DialogButtons;
use ferroui_word_model::edit::{Editor, PictureWatermark, SectionScope, Watermark};
use ferroui_word_model::Color;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Nothing,
    Picture,
    Text,
}

#[derive(Clone, Copy, PartialEq)]
enum Scale {
    /// The size that the picture has now.
    Known,
    /// As large as the text can be.
    Fit,
    Percent(i32),
}

const WORDS: [&str; 10] = [
    "ASAP",
    "CONFIDENTIAL",
    "COPY",
    "DO NOT COPY",
    "DRAFT",
    "ORIGINAL",
    "PERSONAL",
    "SAMPLE",
    "TOP SECRET",
    "URGENT",
];

pub(super) fn open(form: &Rc<Form>) -> bool {
    let (now, known) = form
        .session
        .read(|editor| (editor.watermark(), editor.picture_watermark()));
    let usual = Watermark::default();
    let start = match (&known, &now) {
        (Some(_), _) => Mark::Picture,
        (None, Some(_)) => Mark::Text,
        (None, None) => Mark::Nothing,
    };
    let mark = form.radio(
        &[
            (Mark::Nothing, "No watermark"),
            (Mark::Picture, "Picture"),
            (Mark::Text, "Text"),
        ],
        Some(&start),
    );

    let name = known.as_ref().map_or("", |picture| &picture.name);
    let picture = PictureField::new(form, name);
    let mut scales = vec![
        (Scale::Fit, "Auto"),
        (Scale::Percent(500), "500%"),
        (Scale::Percent(200), "200%"),
        (Scale::Percent(150), "150%"),
        (Scale::Percent(100), "100%"),
        (Scale::Percent(50), "50%"),
    ];
    if known.is_some() {
        scales.insert(0, (Scale::Known, "As it is"));
    }
    let scale = form.choice(&scales, Some(&scales[0].0));
    let pale = known.as_ref().is_none_or(|picture| picture.pale);
    let washout = form.check("Washout", Some(pale));

    let text = form.editable(&WORDS, now.as_deref().unwrap_or("CONFIDENTIAL"));
    let font = form.font(Some(&usual.font));
    let color = form.color(Some(Color::Rgb(usual.color)), None, None);
    let pale = form.check("Semitransparent", Some(true));
    let diagonal = form.radio(&[(true, "Diagonal"), (false, "Horizontal")], Some(&true));

    let preview = Preview::sized(&form.session, 180.0, 230.0);
    let pages = [
        (
            Mark::Picture,
            column([
                picture.view(form),
                row([above("Scale", scale.view()), washout.view()]),
            ]),
        ),
        (
            Mark::Text,
            column([
                above("Text", text.view()),
                above("Font", font.view()),
                row([above("Color", color.view()), pale.view()]),
                heading("Layout"),
                row(diagonal.views()),
            ]),
        ),
    ];
    let parts = pile(pages.iter().map(|(_, view)| view.clone()));
    parts.set_height(240.0);
    let fields = column([row(mark.views()), parts]);
    let view = grid("310,190", [fields, preview.clone().upcast()]);

    let (weak, family) = (Rc::downgrade(form), usual.font.clone());
    let chosen = mark.clone();
    // Gives an editor the watermark. It says whether all that it needs is known.
    let apply = Rc::new(move |editor: &mut Editor| -> bool {
        let Some(form) = weak.upgrade() else {
            return false;
        };
        match chosen.get() {
            Some(Mark::Picture) => {
                let picked = picture.picked().and_then(|(data, name)| {
                    let picture = form.session.add_picture(editor, data, &name)?;
                    Some(PictureWatermark {
                        resource: picture.resource,
                        name,
                        width: picture.width,
                        height: picture.height,
                        scale: None,
                        pale: true,
                    })
                });
                let Some(mut mark) = picked.or(known.clone()) else {
                    return false;
                };
                mark.scale = match scale.get() {
                    Some(Scale::Percent(percent)) => Some(f64::from(percent) / 100.0),
                    Some(Scale::Known) if mark.scale.is_some() => Some(1.0),
                    _ => None,
                };
                // The known one has the size on the page.
                let data = editor.document().resource_data(mark.resource);
                let own = data.and_then(|(data, _)| form.session.picture_size(&data));
                if let Some(size) = own.filter(|_| scale.get() != Some(Scale::Known)) {
                    (mark.width, mark.height) = size;
                }
                mark.pale = washout.is_on();
                editor.set_picture_watermark(&mark);
            }
            Some(Mark::Text) if !text.get().trim().is_empty() => {
                let rgb = color
                    .color()
                    .and_then(|color| editor.resolver().rgb(&color));
                let font = font.changed();
                let font = font.and_then(|name| Some(name.split(" (").next()?.to_owned()));
                editor.set_watermark(Some(&Watermark {
                    text: text.get().trim().to_owned(),
                    font: font.unwrap_or_else(|| family.clone()),
                    color: rgb.unwrap_or([0xC0; 3]),
                    pale: pale.is_on(),
                    diagonal: diagonal.is(&true),
                }));
            }
            _ if now.is_some() || known.is_some() => {
                editor.set_watermark(None);
            }
            _ => {}
        }
        true
    });

    let (weak, own) = (Rc::downgrade(form), Rc::clone(&apply));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        for (one, view) in &pages {
            view.set_is_visible(mark.is(one));
        }
        let (document, base) = form
            .session
            .read(|editor| (editor.document().empty_like(), editor.section_format()));
        let mut editor = Editor::new(document);
        editor.change_page(SectionScope::Document, &mut |section| {
            section.page_size = Some(base.size());
            section.margins = Some(base.page_margins());
        });
        form.allow(own(&mut editor));
        preview.show_page(editor.document());
    });
    let session = form.session.clone();
    form.show(
        "Printed Watermark",
        view,
        DialogButtons::default(),
        move || session.edit(|editor| apply(editor)),
    )
}
