//! Page recording: the drawing of a page as backend-neutral commands.

use crate::{
    ellipse_path, record_page, rounded_rect_path, PageBrush, PageCommand, PageRecorder, PrintPage, PrintPageRoot,
    PrintTicket,
};
use ferroui_base::media::{Brushes, Color, FillRule, GeometryPathSegment, IBrush, IDrawingContextCore};
use ferroui_base::platform::IGeometryImpl;
use ferroui_base::rendering::testing::MockGeometryImpl;
use ferroui_base::{Matrix, Point, Rect, RoundedRect, Size, Thickness, Vector};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, TextBlock};
use std::rc::Rc;
use std::sync::Arc;

fn ticket() -> PrintTicket {
    PrintTicket::new()
        .with_page_media_size(crate::PageMediaSize::custom(400.0, 300.0))
        .with_page_margins(Thickness::uniform(20.0))
}

fn fills(commands: &[PageCommand], found: &mut Vec<PageBrush>) {
    for command in commands {
        match command {
            PageCommand::Fill { brush, .. } => found.push(brush.clone()),
            PageCommand::Group(group) => fills(&group.children, found),
            _ => {}
        }
    }
}

#[test]
fn a_page_is_recorded_inside_its_printable_area() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let red: Rc<dyn IBrush> = Brushes::red();
    let border = Border::new();
    border.set_background(Some(red));
    let ticket = ticket();
    let root = PrintPageRoot::with_content(border, ticket.printable_area().size());
    let page = PrintPage::for_ticket(root.upcast(), &ticket);

    let recorded = record_page(&page, &ticket);
    assert_eq!(Size::new(400.0, 300.0), recorded.page_size);

    // The page is clipped to the printable area, then moved to it.
    let [PageCommand::Group(clip)] = recorded.commands.as_slice() else {
        panic!("one group: {:?}", recorded.commands);
    };
    assert!(clip.clip.is_some());
    let [PageCommand::Group(placed)] = clip.children.as_slice() else {
        panic!("one group: {:?}", clip.children);
    };
    assert_eq!(Matrix::create_translation(20.0, 20.0), placed.transform);

    let mut found = Vec::new();
    fills(&recorded.commands, &mut found);
    assert!(found.contains(&PageBrush::Solid(Color::from_rgb(255, 0, 0))), "{found:?}");
}

#[test]
fn text_is_recorded_with_its_font_and_characters() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let black: Rc<dyn IBrush> = Brushes::black();
    let text = TextBlock::new();
    text.set_text(Some("Hello print"));
    text.set_foreground(Some(black));
    let ticket = ticket();
    let root = PrintPageRoot::with_content(text, ticket.printable_area().size());
    let recorded = record_page(&PrintPage::for_ticket(root.upcast(), &ticket), &ticket);

    assert_eq!("Hello print", recorded.text().concat());
    let mut runs = Vec::new();
    recorded.walk(&mut |command| {
        if let PageCommand::Glyphs(run) = command {
            runs.push(run.clone());
        }
    });
    let run = &runs[0];
    assert!(run.em_size > 0.0);
    assert_eq!(PageBrush::Solid(Color::from_rgb(0, 0, 0)), run.brush);
    // Glyphs advance along the baseline.
    assert!(run.glyphs.windows(2).all(|pair| pair[1].offset.x >= pair[0].offset.x));
}

#[test]
fn states_become_nested_groups_and_empty_groups_are_dropped() {
    let mut recorder = PageRecorder::new();
    let blue: Rc<dyn IBrush> = Brushes::blue();
    recorder.push_opacity_core(0.5);
    recorder.push_transform_core(Matrix::create_scale(2.0, 2.0));
    recorder.draw_ellipse_core(Some(&blue), None, Rect::new(0.0, 0.0, 10.0, 20.0));
    recorder.pop_transform_core();
    recorder.push_clip_core(Rect::new(0.0, 0.0, 5.0, 5.0));
    recorder.pop_clip_core();
    recorder.pop_opacity_core();
    let recorded = recorder.finish(Size::new(100.0, 100.0));

    let [PageCommand::Group(opacity)] = recorded.commands.as_slice() else { panic!("{:?}", recorded.commands) };
    assert_eq!(0.5, opacity.opacity);
    let [PageCommand::Group(scaled)] = opacity.children.as_slice() else { panic!("{:?}", opacity.children) };
    assert_eq!(Matrix::create_scale(2.0, 2.0), scaled.transform);
    let [PageCommand::Fill { path, brush }] = scaled.children.as_slice() else { panic!("{:?}", scaled.children) };
    assert_eq!(PageBrush::Solid(Color::from_rgb(0, 0, 255)), *brush);
    assert_eq!(ellipse_path(Rect::new(0.0, 0.0, 10.0, 20.0)), *path);
    assert!(recorded.is_complete());
}

#[test]
fn what_cannot_be_recorded_is_listed_once() {
    let mut recorder = PageRecorder::new();
    let blue: Rc<dyn IBrush> = Brushes::blue();
    let geometry: Arc<dyn IGeometryImpl> = MockGeometryImpl::rectangle(Rect::new(0.0, 0.0, 10.0, 10.0));
    recorder.draw_geometry_impl_core(Some(&blue), None, &geometry);
    recorder.draw_geometry_impl_core(Some(&blue), None, &geometry);
    let recorded = recorder.finish(Size::new(100.0, 100.0));
    assert!(recorded.commands.is_empty());
    assert_eq!(vec!["geometry without path data"], recorded.unsupported);
}

#[test]
fn transparent_and_missing_brushes_draw_nothing() {
    let mut recorder = PageRecorder::new();
    let transparent: Rc<dyn IBrush> = Brushes::transparent();
    recorder.draw_rectangle_core(
        Some(&transparent),
        None,
        RoundedRect::from(Rect::new(0.0, 0.0, 10.0, 10.0)),
        &Default::default(),
    );
    recorder.draw_ellipse_core(None, None, Rect::new(0.0, 0.0, 10.0, 10.0));
    assert!(recorder.finish(Size::new(10.0, 10.0)).commands.is_empty());
}

#[test]
fn rectangles_and_ellipses_are_closed_bezier_paths() {
    let plain = rounded_rect_path(&RoundedRect::from(Rect::new(1.0, 2.0, 10.0, 20.0)));
    assert_eq!(FillRule::NonZero, plain.fill_rule);
    assert_eq!(
        vec![
            GeometryPathSegment::MoveTo(Point::new(1.0, 2.0)),
            GeometryPathSegment::LineTo(Point::new(11.0, 2.0)),
            GeometryPathSegment::LineTo(Point::new(11.0, 22.0)),
            GeometryPathSegment::LineTo(Point::new(1.0, 22.0)),
            GeometryPathSegment::Close,
        ],
        plain.segments
    );

    let radius = Vector::new(4.0, 4.0);
    let rounded = rounded_rect_path(&RoundedRect::new(Rect::new(0.0, 0.0, 20.0, 20.0), radius, radius, radius, radius));
    assert_eq!(GeometryPathSegment::MoveTo(Point::new(4.0, 0.0)), rounded.segments[0]);
    assert_eq!(4, rounded.segments.iter().filter(|segment| matches!(segment, GeometryPathSegment::CubicTo { .. })).count());
    assert_eq!(Some(&GeometryPathSegment::Close), rounded.segments.last());

    let ellipse = ellipse_path(Rect::new(0.0, 0.0, 20.0, 10.0));
    assert_eq!(GeometryPathSegment::MoveTo(Point::new(20.0, 5.0)), ellipse.segments[0]);
    let GeometryPathSegment::CubicTo { point, .. } = ellipse.segments[1] else { panic!() };
    assert_eq!(Point::new(10.0, 10.0), point);
}
