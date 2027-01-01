//! The presentation in other formats.

use super::{action, stack, text, Context, Page};
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_controls_presentation::{EditorCommand, PresentationPrintOptions, PrintLayout};
use std::rc::Rc;

pub(super) struct ExportPage;

impl ExportPage {
    pub fn new(context: &Context) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        content.children().add(text("Text stays text, and shapes stay sharp at every size."));
        let documents = [
            ("PDF Document", "One page for each slide.", PrintLayout::Slides),
            ("PDF with Notes", "Each slide with its notes below it.", PrintLayout::NotesPages),
            ("PDF Handout", "Six slides on each page.", PrintLayout::Handouts(6)),
        ];
        for (name, about, layout) in documents {
            let context = context.clone();
            content.children().add(action("Export", name, about, move || {
                context.leave(|editor| {
                    let options = editor.print_options();
                    editor.set_print_options(PresentationPrintOptions { layout, ..options.clone() });
                    editor.execute(EditorCommand::ExportPdf);
                    editor.set_print_options(options);
                });
            }));
        }
        let pictures = context.clone();
        content.children().add(action(
            "ExportPictures",
            "Pictures",
            "A PNG picture of each slide, in a folder.",
            move || {
                pictures.run(EditorCommand::ExportPictures);
            },
        ));
        (Rc::new(Self), content.upcast())
    }
}

impl Page for ExportPage {
    fn show(&self) {}
}
