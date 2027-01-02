use super::*;
use crate::color::ColorMap;
use crate::drawing::{ImageCache, NoImages, Painter};
use crate::properties::ThemeContext;
use crate::text::ListStyle;
use crate::theme::Theme;
use crate::xml::parse;
use ferroui_document_text::TextContext;
use ferroui_geometry::Point;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use std::rc::Rc;

fn with_context(test: impl FnOnce(&TextContext, &Renderer)) {
    let _scope = FerroLocator::enter_scope();
    let renderer = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(renderer.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(renderer.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(renderer.render_interface().clone());
    test(&TextContext::new(), &renderer);
}

/// A table whose cells are named by their row and column: `00`, `01` and so on.
fn named(rows: usize, columns: usize) -> Table {
    let mut table = Table::new(rows, columns, 914_400 * columns as i64, BuiltInStyle::DEFAULT);
    for row in 0..rows {
        for column in 0..columns {
            *table.cell_mut(row, column).unwrap() = TableCell::new(&format!("{row}{column}"));
        }
    }
    table
}

/// The cells that are shown, with the rows and columns they are over.
fn shown(table: &Table) -> Vec<String> {
    let mut cells = Vec::new();
    for row in 0..table.rows.len() {
        for column in 0..table.columns.len() {
            let cell = table.cell(row, column).unwrap();
            if !cell.is_merged() {
                let text = cell.text.as_ref().unwrap().text().replace('\n', "+");
                let span = (cell.row_span, cell.column_span);
                cells.push(if span == (1, 1) { text } else { format!("{text}({}x{})", span.0, span.1) });
            }
        }
    }
    cells
}

fn layout(context: &TextContext, table: &Table, previous: Option<&TableLayout>) -> TableLayout {
    let (theme, map) = (Theme::office(), ColorMap::default());
    let style = TableStyleList::default().of(&table.properties);
    let input = TableInput {
        table,
        style: style.as_deref(),
        styles: &ListStyle::default(),
        context: ThemeContext { theme: &theme, map: &map },
        field: &|_| None,
        objects: None,
        previous,
    };
    TableLayout::new(context, input)
}

#[test]
fn a_table_is_written_as_it_was_read() {
    let element = parse(
        r#"<a:tbl><a:tblPr firstRow="1" bandRow="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:tableStyleId>{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}</a:tableStyleId></a:tblPr><a:tblGrid><a:gridCol w="100"><a:extLst><a:ext uri="{1}"/></a:extLst></a:gridCol><a:gridCol w="200"/></a:tblGrid><a:tr h="300"><a:tc gridSpan="2"><a:txBody><a:bodyPr/><a:lstStyle/><a:p/></a:txBody><a:tcPr marL="1" marR="2" marT="3" marB="4" vert="vert" anchor="ctr" anchorCtr="1" horzOverflow="overflow"><a:lnL w="5"><a:noFill/></a:lnL><a:lnBlToTr/><a:cell3D><a:bevel/></a:cell3D><a:noFill/></a:tcPr></a:tc><a:tc hMerge="1"><a:txBody><a:bodyPr/><a:lstStyle/><a:p/></a:txBody><a:tcPr/></a:tc><a:extLst><a:ext uri="{2}"/></a:extLst></a:tr></a:tbl>"#,
    );
    assert_eq!(Table::read(&element).write(), element);
}

#[test]
fn a_style_is_written_as_it_was_read() {
    let element = parse(
        r#"<a:tblStyleLst def="{1}"><a:tblStyle styleId="{1}" styleName="One"><a:tblBg><a:fillRef idx="3"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="3"/></a:tblBg><a:wholeTbl><a:tcTxStyle b="on" i="off"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="dk1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:left><a:ln w="12700"/></a:left><a:insideV><a:lnRef idx="1"/></a:insideV></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl><a:nwCell><a:tcStyle/></a:nwCell></a:tblStyle></a:tblStyleLst>"#,
    );
    assert_eq!(TableStyleList::read(&element).write(), element);
    for style in BuiltInStyle::all() {
        let built = style.build();
        assert_eq!(TableStyle::read(&built.write("tblStyle")), built, "{}", built.name);
        ferroui_openxml::schema::validate(&built.write("tblStyle"), 10);
    }
    let ids: std::collections::HashSet<_> = BuiltInStyle::all().iter().map(|style| style.id).collect();
    assert_eq!(ids.len(), BuiltInStyle::all().len());
}

#[test]
fn merged_cells_follow_changes_of_rows_and_columns() {
    let mut table = named(3, 3);
    table.merge(CellRange::between((0, 0), (1, 1)));
    assert_eq!(shown(&table), ["00+01+10+11(2x2)", "02", "12", "20", "21", "22"]);
    assert_eq!(table.anchor(1, 1), (0, 0));
    assert_eq!(table.expand(CellRange::between((1, 1), (1, 2))), CellRange { row: 0, column: 0, rows: 2, columns: 3 });
    // A row in the middle makes the cell higher, one in front of it does not.
    table.insert_rows(1, 1, 0);
    table.insert_rows(0, 1, 0);
    assert_eq!(shown(&table), ["", "", "", "00+01+10+11(3x2)", "02", "", "12", "20", "21", "22"]);
    table.insert_columns(1, 1, 0);
    assert_eq!(table.region(3, 2), CellRange { row: 1, column: 0, rows: 3, columns: 3 });
    // The text of a merged cell stays when its first row is removed.
    table.delete_rows(0..2);
    table.delete_columns(0..2);
    assert_eq!(shown(&table), ["00+01+10+11(2x1)", "", "12", "21", "22"]);
    assert!(table.delete_columns(0..1) && !table.delete_rows(0..9));
}

#[test]
fn a_cell_is_split_and_the_others_keep_their_form() {
    let mut table = named(2, 2);
    table.split(0, 0, 2, 3);
    assert_eq!((table.rows.len(), table.columns.len()), (3, 4));
    assert_eq!(shown(&table), ["00", "", "", "01(2x1)", "", "", "", "10(1x3)", "11"]);
    assert_eq!(table.width(), 2 * 914_400);
    // A merged cell is divided along the lines it has.
    let mut table = named(1, 4);
    table.merge(CellRange::between((0, 0), (0, 3)));
    table.split(0, 0, 1, 2);
    assert_eq!(shown(&table), ["00+01+02+03(1x2)", "(1x2)"]);
}

#[test]
fn cells_are_copied_into_a_table_that_grows_for_them() {
    let mut source = named(2, 2);
    source.merge(CellRange::between((0, 0), (0, 1)));
    let part = source.slice(CellRange::between((0, 1), (1, 1)));
    let mut table = named(2, 2);
    table.paste(1, 1, &part);
    assert_eq!(shown(&table), ["00", "01", "", "10", "00+01(1x2)", "", "10", "11"]);
}

#[test]
fn a_line_is_set_on_both_sides() {
    let mut table = named(3, 3);
    let line = Line { width: Some(38_100), ..Line::none() };
    table.set_borders(CellRange::cell(1, 1), BorderSides::OUTSIDE, Some(&line));
    let borders = |row, column| table.cell(row, column).unwrap().properties.clone().unwrap_or_default().borders.clone();
    assert_eq!(borders(0, 1).bottom.as_ref(), Some(&line));
    assert_eq!(borders(1, 0).right.as_ref(), Some(&line));
    assert_eq!(borders(1, 2).left.as_ref(), Some(&line));
    assert_eq!(borders(2, 1).top.as_ref(), Some(&line));
    assert_eq!(borders(0, 0), CellBorders::default());
}

#[test]
fn rows_grow_with_their_text_and_merged_cells_with_their_rows() {
    with_context(|context, _| {
        let mut table = named(3, 2);
        *table.cell_mut(1, 0).unwrap() = TableCell::new(&"many words that wrap ".repeat(6));
        let plain = layout(context, &table, None);
        let height = |layout: &TableLayout, row: usize| layout.rows[row + 1] - layout.rows[row];
        let saved = ferroui_openxml::units::emu_to_pixels(Table::ROW_HEIGHT);
        assert!((height(&plain, 0) - saved).abs() < 0.01 && height(&plain, 1) > 3.0 * saved);
        assert_eq!(plain.cells.len(), 6);
        // Over two rows there is more room for the text, and only what is missing is added.
        table.merge(CellRange::between((1, 0), (2, 0)));
        let merged = layout(context, &table, None);
        assert!((height(&merged, 1) - saved).abs() < 0.01);
        let cell = merged.cell(2, 0).unwrap();
        assert_eq!((cell.range.row, cell.range.rows), (1, 2));
        assert!((cell.bounds.height - cell.text.layout.needed(&Default::default())).abs() < 0.01);
        assert_eq!(merged.cell_at(cell.bounds.center()).unwrap().range, cell.range);
        assert_eq!(merged.column_line_at(Point::new(95.0, 10.0), 2.0), Some(0));
        assert_eq!(merged.row_line_at(Point::new(10.0, merged.rows[2]), 2.0), None, "a merged cell has no line in it");
        assert_eq!(merged.row_line_at(Point::new(100.0, merged.rows[2]), 2.0), Some(1));
    });
}

#[test]
fn texts_are_taken_over_from_the_layout_before() {
    with_context(|context, _| {
        let mut table = named(3, 3);
        let before = layout(context, &table, None);
        *table.cell_mut(1, 1).unwrap() = TableCell::new("x");
        let after = layout(context, &table, Some(&before));
        let same = before.cells.iter().zip(&after.cells).filter(|(a, b)| Rc::ptr_eq(&a.text, &b.text)).count();
        assert_eq!(same, 8);
    });
}

#[test]
fn the_part_that_counts_most_gives_the_look() {
    with_context(|context, _| {
        let mut table = named(4, 3);
        table.properties.first_column = true;
        let layout = layout(context, &table, None);
        let fill = |row, column| layout.cell(row, column).unwrap().fill.clone().unwrap().value;
        assert_eq!(fill(0, 1), fill(1, 0), "the heading and the first column");
        assert_ne!(fill(1, 1), fill(2, 1), "the bands");
        assert_eq!(fill(1, 1), fill(3, 1));
        // The heading has a thick line under it.
        let y = layout.rows[1];
        let under = layout.borders.iter().find(|border| border.from.y == y && border.to.y == y).unwrap();
        assert_eq!(under.line.value.width, Some(38_100));
        assert_eq!(under.to.x - under.from.x, layout.size().width, "one line for all columns");
        // From right to left the first column is at the right.
        table.properties.right_to_left = true;
        let mirrored = self::layout(context, &table, None);
        assert!(mirrored.cell(0, 0).unwrap().bounds.x > mirrored.cell(0, 2).unwrap().bounds.x);
    });
}

#[test]
fn a_table_without_a_style_has_the_lines_of_a_grid() {
    let styles = TableStyleList::default();
    let mut properties = named(2, 2).properties;
    properties.style = None;
    assert_eq!(styles.of(&properties).unwrap().id, styles.find(BuiltInStyle::TABLE_GRID).unwrap().id);
    // One that nobody knows has nothing.
    properties.style = Some("{00000000-0000-0000-0000-000000000000}".into());
    assert!(styles.of(&properties).is_none());
}

#[test]
fn every_style_is_drawn() {
    with_context(|context, renderer| {
        let (theme, map, images) = (Theme::office(), ColorMap::default(), ImageCache::default());
        let painter = Painter {
            render: &**renderer.render_interface(),
            images: &images,
            source: &NoImages,
            context: ThemeContext { theme: &theme, map: &map },
        };
        for style in BuiltInStyle::all() {
            let mut table = named(3, 3);
            table.properties.style = Some(style.id.into());
            let scene = painter.table(&layout(context, &table, None), 0.0);
            assert!(scene.count() >= 9, "{}", style.name());
        }
    });
}
