//! The Markdown control through the public builders.
use crate::generated::markdown::*;
use crate::{signal, IntoElement};
use ferroui_controls::documents::Paragraph;
use ferroui_controls_markdown::MarkdownTextBlock;

fn paragraphs(target: &MarkdownTextBlock) -> Vec<String> {
    target
        .blocks()
        .snapshot()
        .iter()
        .filter_map(|block| block.cast::<Paragraph>())
        .map(|paragraph| paragraph.inlines().text().unwrap_or_default())
        .collect()
}

#[test]
fn the_markdown_builder_follows_a_signal() {
    ferroui_controls_markdown::register_types();
    let text = signal(Some("# Title".to_string()));
    let (control, owner) = markdown_text_block().markdown(move || text.get()).into_element().mount_root();
    let target = control.cast::<MarkdownTextBlock>().expect("a MarkdownTextBlock");
    assert_eq!(vec!["Title".to_string()], paragraphs(&target));

    text.set(Some("one\n\ntwo".to_string()));
    assert_eq!(vec!["one".to_string(), "two".to_string()], paragraphs(&target));
    owner.dispose();
}
