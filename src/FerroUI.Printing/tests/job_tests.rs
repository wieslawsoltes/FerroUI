//! `PrintJob`: progress, cancellation and completion.

use super::support::{FakePrintProvider, PlainDocument};
use super::support::ready;
use crate::{
    IPrintProvider, PageRange, PrintError, PrintJob, PrintJobProgress, PrintJobResult, PrintJobStatus,
    PrintSettings, PrintTicket,
};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use std::cell::RefCell;
use std::rc::Rc;

fn settings(ticket: PrintTicket) -> PrintSettings {
    PrintSettings::new(None, ticket)
}

#[test]
fn spooling_reports_the_progress_of_the_selected_pages() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let document = PlainDocument::new(5);
    let ticket = PrintTicket::new().with_page_ranges(vec![PageRange::new(2, 3), PageRange::single(5)]);
    let job = PrintJob::new("Report", document.clone(), settings(ticket.clone()));
    let progress = Rc::new(RefCell::new(Vec::new()));
    let log = progress.clone();
    let _subscription = job.progress_changed(move |p| log.borrow_mut().push(*p));

    let mut spooled = Vec::new();
    let count = job
        .spool_pages(&ticket, |number, page| {
            assert_eq!(ticket.printable_area(), page.content_rect);
            spooled.push(number);
            Ok(())
        })
        .unwrap();

    assert_eq!(3, count);
    assert_eq!(vec![2, 3, 5], spooled);
    assert_eq!(1, document.paginations.get());
    let expected: Vec<_> =
        (0..=3).map(|pages_spooled| PrintJobProgress { pages_spooled, page_count: Some(3) }).collect();
    assert_eq!(expected, *progress.borrow());
    assert_eq!(PrintJobStatus::Spooling, job.status());
}

#[test]
fn a_canceled_job_stops_at_the_next_page() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let document = PlainDocument::new(10);
    let job = PrintJob::new("Report", document.clone(), settings(PrintTicket::new()));
    *document.cancel_after.borrow_mut() = Some((job.clone(), 2));

    let mut spooled = 0;
    let result = job.spool_pages(&PrintTicket::new(), |_, _| {
        spooled += 1;
        Ok(())
    });
    assert_eq!(Err(PrintJobResult::Canceled), result);
    assert_eq!(2, spooled);
    assert_eq!(3, document.produced.get(), "the third page is produced and dropped");

    // A job canceled before it starts produces nothing.
    let document = PlainDocument::new(10);
    let job = PrintJob::new("Report", document.clone(), settings(PrintTicket::new()));
    job.cancel();
    assert_eq!(Err(PrintJobResult::Canceled), job.spool_pages(&PrintTicket::new(), |_, _| Ok(())));
    assert_eq!(0, document.paginations.get());
}

#[test]
fn a_failing_page_or_no_selected_page_fails_the_job() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let job = PrintJob::new("Report", PlainDocument::new(3), settings(PrintTicket::new()));
    let result = job.spool_pages(&PrintTicket::new(), |number, _| {
        if number == 2 {
            Err(PrintError::Io("disk full".to_string()))
        } else {
            Ok(())
        }
    });
    assert_eq!(Err(PrintJobResult::Failed(PrintError::Io("disk full".to_string()))), result);

    let ticket = PrintTicket::new().with_page_ranges(vec![PageRange::from_page(7)]);
    let job = PrintJob::new("Report", PlainDocument::new(3), settings(ticket.clone()));
    assert!(matches!(job.spool_pages(&ticket, |_, _| Ok(())), Err(PrintJobResult::Failed(PrintError::Document(_)))));
}

#[test]
fn a_job_completes_once() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let job = PrintJob::new("Report", PlainDocument::new(1), settings(PrintTicket::new()));
    let completions = Rc::new(RefCell::new(Vec::new()));
    let log = completions.clone();
    let subscription = job.completed(move |result| log.borrow_mut().push(result.clone()));

    assert_eq!(PrintJobResult::Canceled, job.complete(PrintJobResult::Canceled));
    assert_eq!(PrintJobResult::Canceled, job.complete(PrintJobResult::Submitted { page_count: 1 }));
    assert_eq!(vec![PrintJobResult::Canceled], *completions.borrow());
    assert_eq!(Some(PrintJobResult::Canceled), job.result());
    assert_eq!(PrintJobStatus::Completed, job.status());
    drop(subscription);
}

#[test]
fn a_provider_prints_a_job_with_its_ranges() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let provider = FakePrintProvider::new();
    let ticket = PrintTicket::new().with_page_ranges(vec![PageRange::from_page(3)]);
    let job = PrintJob::new("Report", PlainDocument::new(4), settings(ticket));
    let result = ready(provider.print_async(job.clone()));
    assert_eq!(PrintJobResult::Submitted { page_count: 2 }, result);
    assert_eq!(vec![3, 4], *provider.printed.borrow());
    assert_eq!(Some(result), job.result());
}
