//! A small page that shows what the fields of a dialog would do. It is laid out and drawn like the
//! pages of the document, so it shows what the document will look like.

use crate::canvas::{brush, pen};
use crate::session::WordSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref,
    StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_controls_office::SceneTarget;
use ferroui_document_text::TextContext;
use ferroui_word_layout::{Layout, Options, PaintOptions, Scene};
use ferroui_word_model::edit::{Editor, SectionScope, Selection};
use ferroui_word_model::{
    Color, Document, PageMargins, PageSize, ParagraphProps, RunProps, StoryId,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The first page of a document that was made for the preview.
#[repr(C)]
pub struct Preview {
    base: Control,
    session: RefCell<Option<Rc<WordSession>>>,
    layout: RefCell<Option<Layout>>,
    scene: RefCell<Option<Rc<Scene>>>,
    /// The size of the page and how large it is drawn.
    page: Cell<(f64, f64, f64)>,
    /// A whole page is shown, with the edge of the paper.
    is_paper: Cell<bool>,
}

ferro_class!(Preview: Control);
ferroui_base::ferro_class_info!(Preview { new: Preview::new });
ferro_impl_classes!(Preview: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(Preview: InputElementImpl, FerroObjectImpl);

impl VisualImpl for Preview {
    fn render(this: &Self, context: &mut DrawingContext) {
        let area = Rect::from_size(this.bounds().size());
        let fill = |context: &mut DrawingContext, color: u32, edge: bool, area: Rect| {
            let pen = edge.then(|| pen(0x6080_8080, 1.0));
            context.draw_rectangle(
                Some(&brush(color)),
                pen.as_ref(),
                area.inflate(-0.5),
                0.0,
                0.0,
                &Default::default(),
            );
        };
        let (width, height, scale) = this.page.get();
        let mut corner = (0.0, 0.0);
        if this.is_paper.get() {
            corner = (
                ((area.width - width * scale) / 2.0).max(0.0).floor(),
                ((area.height - height * scale) / 2.0).max(0.0).floor(),
            );
            let paper = Rect::new(corner.0, corner.1, width * scale, height * scale);
            fill(context, 0xFFFF_FFFF, true, paper);
        } else {
            fill(context, 0xFFFF_FFFF, true, area);
        }
        if let Some(scene) = this.scene.borrow().as_ref() {
            let clip = context.push_clip(area.inflate(-1.0));
            let matrix =
                Matrix::create_scale(scale, scale) * Matrix::create_translation(corner.0, corner.1);
            let state = context.push_transform(matrix);
            scene.draw(&mut SceneTarget::new(context));
            context.pop(state);
            context.pop(clip);
        }
    }
}

impl Preview {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            session: RefCell::default(),
            layout: RefCell::default(),
            scene: RefCell::default(),
            page: Cell::new((1.0, 1.0, 1.0)),
            is_paper: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    /// A preview of the size of a dialog's field.
    pub fn sized(session: &Rc<WordSession>, width: f64, height: f64) -> Ref<Self> {
        let this = Self::new();
        *this.session.borrow_mut() = Some(session.clone());
        this.set_width(width);
        this.set_height(height);
        this
    }

    /// Shows the first page of a document as large as the preview is wide.
    pub fn show(&self, document: &Document) {
        self.show_scaled(document, None);
    }

    /// Shows the whole first page of a document.
    pub fn show_page(&self, document: &Document) {
        self.is_paper.set(true);
        self.show_scaled(document, Some(()));
    }

    fn show_scaled(&self, document: &Document, whole: Option<()>) {
        let session = self.session.borrow().clone();
        let Some(session) = session else { return };
        let mut known = self.layout.borrow_mut();
        let layout = match &mut *known {
            Some(layout) => {
                layout.update(document, Options::default());
                layout
            }
            None => {
                let text = Rc::clone(&TextContext::current());
                known.insert(Layout::new(text, document, Options::default()))
            }
        };
        layout.ensure_page(0);
        let (width, height) = layout.page_size(0);
        let room = (self.width(), self.height());
        let scale = match whole {
            Some(()) => ((room.0 - 2.0) / width).min((room.1 - 2.0) / height),
            None => room.0 / width,
        };
        self.page.set((width, height, scale));
        let options = PaintOptions {
            scale: scale * 2.0,
            background: true,
            ..PaintOptions::default()
        };
        let scene = session.layout(|_, painter| layout.paint(0, painter, options));
        *self.scene.borrow_mut() = scene;
        self.invalidate_visual();
    }

    /// An editor with text for the preview, in the styles of a document: its page is as large as
    /// the preview, and a part of it can be pale.
    pub fn editor(&self, session: &WordSession, lines: &[(&str, bool)]) -> Editor {
        let mut editor = Editor::new(session.read(|editor| editor.document().empty_like()));
        let text: Vec<&str> = lines.iter().map(|(text, _)| *text).collect();
        editor.insert_text(&text.join("\n"));
        let size = PageSize {
            width: (self.width() * 15.0) as i32,
            height: (self.height() * 15.0) as i32,
            landscape: false,
            code: None,
        };
        editor.change_page(SectionScope::Document, &mut |section| {
            *section = Default::default();
            section.page_size = Some(size);
            section.margins = Some(PageMargins {
                top: 120,
                right: 180,
                bottom: 0,
                left: 180,
                header: 0,
                footer: 0,
                gutter: 0,
            });
        });
        for (index, (_, is_pale)) in lines.iter().enumerate() {
            if *is_pale {
                select_paragraph(&mut editor, index);
                let pale = RunProps {
                    color: Some(Color::Rgb([0xA0; 3])),
                    ..RunProps::default()
                };
                editor.format_text(&pale);
            }
        }
        editor
    }
}

/// Selects a paragraph of the text of a preview.
pub(super) fn select_paragraph(editor: &mut Editor, index: usize) {
    use ferroui_word_model::{Path, Position};
    let start = Position::new(StoryId::BODY, Path::top(index), 0);
    let length = editor
        .document()
        .paragraph(&start)
        .map_or(0, |paragraph| paragraph.text.len());
    let end = start.with_offset(length);
    editor.select(Selection::new(start, end));
}

/// A document with only text in a font, for previews that show a page as a whole.
pub(super) fn filled_page(editor: &mut Editor) {
    let words = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor \
                 incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud \
                 exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. ";
    let paragraph = words.repeat(3);
    let text = vec![paragraph.trim(); 14].join("\n");
    editor.insert_text(&text);
    let start = editor.document().start_of(StoryId::BODY);
    let end = editor.document().end_of(StoryId::BODY);
    editor.select(Selection::new(start, end));
    editor.format_text(&RunProps {
        color: Some(Color::Rgb([0x90; 3])),
        ..RunProps::default()
    });
    editor.format_paragraphs(&ParagraphProps::default());
}
