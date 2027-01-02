//! The look of characters that are not in the text: in charts, graphics, shapes and equations.

use super::charts::chart;
use super::diagrams::diagram;
use super::{run, settle, stage, Stage};
use crate::{WordCommand, WordFlyout};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::CharacterProperties;
use ferroui_openxml_charts::Part;
use ferroui_word_model::{FontRef, RunProps};

impl Stage {
    fn chart_characters(&self, part: Part) -> CharacterProperties {
        let chart = self.session.selected_chart().expect("a chart is selected");
        chart.space.characters_of(part)
    }

    fn size(&self) -> Option<i32> {
        self.editor.canvas().format().expect("a format").run.size
    }

    fn is_on(&self, command: WordCommand) -> bool {
        let canvas = self.editor.canvas();
        let format = canvas.format().expect("a format");
        canvas.state(command, &format).is_checked
    }
}

#[test]
fn font_commands_change_the_selected_part_of_a_chart() {
    run(|| {
        let stage = chart();
        // The cells with the data took the keys.
        stage.editor.canvas().focus();
        let title = stage.chart_characters(Part::Title);
        stage.session.select_chart_part(Some(Part::Legend));
        settle();
        let before = stage.size().expect("the legend has a size");
        assert!(!stage.is_on(WordCommand::Bold));
        stage.keys("Ctrl+B");
        assert!(stage.is_on(WordCommand::Bold));
        assert!(stage.run(WordCommand::GrowFontPoint));
        assert_eq!(stage.size(), Some(before + 2));
        stage
            .editor
            .remember_choice(WordFlyout::FontColor, PaletteColor::Rgb(0x00_70C0));
        assert!(stage.editor.apply_last_color(WordFlyout::FontColor));
        assert!(stage.editor.canvas().format_text(&RunProps {
            font_ascii: Some(FontRef::Name("Georgia".into())),
            ..RunProps::default()
        }));
        let legend = stage.chart_characters(Part::Legend);
        assert_eq!(legend.bold, Some(true));
        assert_eq!(legend.size, Some((before + 2) * 50));
        assert_eq!(legend.fill, Some(Fill::Solid(DrawingColor::rgb(0x00_70C0))));
        assert_eq!(legend.latin.expect("a font").typeface, "Georgia");
        assert_eq!(stage.chart_characters(Part::Title), title);

        // All of them are one step each.
        for _ in 0..4 {
            stage.keys("Ctrl+Z");
        }
        assert!(!stage.is_on(WordCommand::Bold));
        assert_eq!(stage.size(), Some(before));

        // Without a part the whole chart is meant.
        stage.session.select_chart_part(None);
        settle();
        stage.keys("Ctrl+I");
        for part in [Part::Title, Part::Legend] {
            assert_eq!(stage.chart_characters(part).italic, Some(true), "{part:?}");
        }
    });
}

#[test]
fn font_commands_change_the_nodes_of_a_graphic() {
    run(|| {
        let stage = diagram();
        let ids: Vec<_> = {
            let drawn = stage.session.selected_diagram().expect("it is selected");
            let nodes = drawn.diagram.outline().into_iter();
            nodes.map(|entry| entry.id).collect()
        };
        assert!(stage.session.change_diagram(|diagram| {
            let named = ids.iter().zip(["One", "Two"]);
            named.fold(false, |done, (id, text)| diagram.set_text(id, text) | done)
        }));
        let bold = |index: usize| {
            let drawn = stage.session.selected_diagram().expect("it is selected");
            let text = drawn.diagram.text(&ids[index]).expect("a text");
            text.paragraphs[0].runs[0].properties.bold
        };
        stage.session.select_diagram_node(Some(&ids[1]));
        settle();
        stage.keys("Ctrl+B");
        assert_eq!((bold(0), bold(1)), (None, Some(true)));
        // The text has the size that fits, until it gets one.
        let fitted = stage.size().expect("a size");
        assert!(stage.run(WordCommand::ShrinkFontPoint));
        assert_eq!(stage.size(), Some(fitted - 2));
        stage.session.select_diagram_node(None);
        settle();
        assert!(stage.run(WordCommand::Bold));
        assert_eq!((bold(0), bold(1)), (Some(true), Some(true)));
    });
}

#[test]
fn font_commands_and_symbols_go_to_the_equation_with_the_caret() {
    run(|| {
        let stage = stage();
        stage.run(WordCommand::InsertEquation);
        stage.write("ab");
        stage.keys("Shift+Left");
        stage
            .editor
            .remember_choice(WordFlyout::FontColor, PaletteColor::Rgb(0xC0_0000));
        assert!(stage.editor.apply_last_color(WordFlyout::FontColor));
        let canvas = stage.editor.canvas();
        let (math, part) = canvas.equation().expect("the caret stays in it");
        assert!(!part.is_empty());
        let element = math.to_element().to_xml();
        assert_eq!(element.matches("C00000").count(), 1, "{element}");

        // A symbol takes the place of what is selected, and the caret is behind it.
        let symbols = stage.editor.flyout_choices(WordFlyout::Symbols);
        assert!(symbols.expect("symbols").pick(0));
        settle();
        assert!(canvas.is_in_equation());
        stage.write("c");
        let equations = stage.equations();
        assert_eq!(equations.len(), 1);
        let letters: Vec<char> = equations[0].chars().collect();
        assert_eq!((letters[0], letters[2], letters.len()), ('a', 'c', 3));
        assert_eq!(stage.text(0), "#");
    });
}
