//! IPP: messages, the HTTP client, printer attributes, job attributes, PWG raster, and the spooler
//! of macOS and Linux against a local server that answers as CUPS does.

use crate::ipp::http::{read_response, request_bytes, IppEndpoint};
use crate::ipp::mapping::{capabilities_of, document_format, is_local, job_attributes, media_of_pwg_name, printer_of};
use crate::ipp::message::*;
use crate::ipp::pwg_raster::{decode_lines, encode_line, page_header, PwgPageHeader, PwgRasterWriter};
use crate::{
    Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName, PageOrientation, PageResolution,
    PrintTicket, PrinterStatus,
};
use std::io::BufReader;

fn text(tag: u8, value: &str) -> IppValue {
    IppValue::Text(tag, value.to_string())
}

/// A `printer-attributes` group as CUPS sends it for a driverless printer.
pub(crate) fn printer_group(formats: &[&str]) -> IppGroup {
    let attribute = |name: &str, values: Vec<IppValue>| IppAttribute { name: name.to_string(), values };
    IppGroup {
        tag: PRINTER_ATTRIBUTES,
        attributes: vec![
            attribute("printer-name", vec![text(TAG_NAME, "Office")]),
            attribute(
                "printer-uri-supported",
                vec![text(TAG_URI, "ipps://localhost:631/printers/Office"), text(TAG_URI, "ipp://localhost:631/printers/Office")],
            ),
            attribute("printer-info", vec![text(TAG_TEXT, "Office printer")]),
            attribute("printer-location", vec![text(TAG_TEXT, "Second floor")]),
            attribute("printer-make-and-model", vec![text(TAG_TEXT, "Example IPP Everywhere")]),
            attribute("printer-state", vec![IppValue::Enum(3)]),
            attribute("printer-state-reasons", vec![text(TAG_KEYWORD, "none")]),
            attribute(
                "media-supported",
                vec![
                    text(TAG_KEYWORD, "na_letter_8.5x11in"),
                    text(TAG_KEYWORD, "iso_a4_210x297mm"),
                    text(TAG_KEYWORD, "custom_postcard_100x148mm"),
                    text(TAG_KEYWORD, "custom_min_76.2x127mm"),
                    text(TAG_KEYWORD, "custom_max_215.9x355.6mm"),
                ],
            ),
            attribute("media-left-margin-supported", vec![IppValue::Integer(635), IppValue::Integer(0)]),
            attribute("media-top-margin-supported", vec![IppValue::Integer(423)]),
            attribute("sides-supported", vec![text(TAG_KEYWORD, "one-sided"), text(TAG_KEYWORD, "two-sided-long-edge")]),
            attribute("print-color-mode-supported", vec![text(TAG_KEYWORD, "color"), text(TAG_KEYWORD, "monochrome")]),
            attribute("orientation-requested-supported", vec![IppValue::Enum(3), IppValue::Enum(4), IppValue::Enum(5)]),
            attribute("copies-supported", vec![IppValue::Range(1, 99)]),
            attribute("printer-resolution-supported", vec![IppValue::Resolution(300, 300, 3), IppValue::Resolution(236, 236, 4)]),
            attribute(
                "multiple-document-handling-supported",
                vec![
                    text(TAG_KEYWORD, "separate-documents-collated-copies"),
                    text(TAG_KEYWORD, "separate-documents-uncollated-copies"),
                ],
            ),
            attribute("number-up-supported", vec![IppValue::Range(1, 4)]),
            attribute("document-format-supported", formats.iter().map(|format| text(TAG_MIME_TYPE, format)).collect()),
        ],
    }
}

#[test]
fn messages_encode_and_decode() {
    let mut request = IppMessage::request(GET_PRINTER_ATTRIBUTES, 7);
    request.add(OPERATION_ATTRIBUTES, "printer-uri", vec![text(TAG_URI, "ipp://localhost/printers/Office")]);
    request.add(OPERATION_ATTRIBUTES, "requested-attributes", vec![IppValue::keyword("media-supported"), IppValue::keyword("sides-supported")]);
    request.add(
        JOB_ATTRIBUTES,
        "media-col",
        vec![IppValue::Collection(vec![
            ("media-size".to_string(), vec![IppValue::Collection(vec![
                ("x-dimension".to_string(), vec![IppValue::Integer(21000)]),
                ("y-dimension".to_string(), vec![IppValue::Integer(29700)]),
            ])]),
            ("media-type".to_string(), vec![IppValue::keyword("stationery")]),
        ])],
    );
    request.add(JOB_ATTRIBUTES, "printer-resolution", vec![IppValue::Resolution(600, 600, 3)]);
    request.add(JOB_ATTRIBUTES, "copies", vec![IppValue::Integer(2)]);
    request.data = b"%PDF".to_vec();

    let bytes = request.encode();
    assert_eq!(&[2, 0, 0x00, 0x0B, 0, 0, 0, 7, OPERATION_ATTRIBUTES], &bytes[..9]);
    let decoded = IppMessage::decode(&bytes).unwrap();
    assert_eq!(request, decoded);
    assert_eq!(b"%PDF", decoded.data.as_slice());
    let operation = decoded.groups(OPERATION_ATTRIBUTES).next().unwrap();
    assert_eq!(Some("utf-8"), operation.text("attributes-charset"));
    assert_eq!(vec!["media-supported", "sides-supported"], operation.texts("requested-attributes"));

    assert!(IppMessage::decode(&bytes[..20]).is_err(), "a truncated message");
    let mut response = IppMessage::request(0, 7);
    response.code = 0x0400;
    assert!(!response.is_success());
}

#[test]
fn http_requests_and_responses() {
    let request = String::from_utf8(request_bytes("localhost", 631, "/printers/Office", b"body")).unwrap();
    assert!(request.starts_with("POST /printers/Office HTTP/1.1\r\nHost: localhost:631\r\n"));
    assert!(request.contains("Content-Type: application/ipp\r\nContent-Length: 4\r\n"));
    assert!(request.ends_with("\r\n\r\nbody"));

    let plain = b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: 5\r\n\r\nhello";
    assert_eq!(b"hello".to_vec(), read_response(BufReader::new(&plain[..])).unwrap());
    let chunked = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2;x=y\r\nlo\r\n0\r\n\r\n";
    assert_eq!(b"hello".to_vec(), read_response(BufReader::new(&chunked[..])).unwrap());
    let to_end = b"HTTP/1.0 200 OK\r\n\r\nhello";
    assert_eq!(b"hello".to_vec(), read_response(BufReader::new(&to_end[..])).unwrap());
    let refused = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n";
    assert!(read_response(BufReader::new(&refused[..])).is_err());

    assert_eq!(
        Some((IppEndpoint::Tcp { host: "printer.local".into(), port: 631 }, "/ipp/print".to_string())),
        IppEndpoint::from_uri("ipp://printer.local/ipp/print")
    );
    assert_eq!(
        Some((IppEndpoint::Tcp { host: "::1".into(), port: 8631 }, "/".to_string())),
        IppEndpoint::from_uri("ipp://[::1]:8631")
    );
    assert_eq!(None, IppEndpoint::from_uri("ipps://printer.local/ipp/print"));
    assert!(is_local("ipp://localhost:631/printers/Office") && !is_local("ipp://printer.local/ipp/print"));
}

#[test]
fn printer_attributes_become_a_printer_and_capabilities() {
    let group = printer_group(&["application/pdf", "image/pwg-raster"]);
    let printer = printer_of(&group, Some("Office")).unwrap();
    assert_eq!("ipp://localhost:631/printers/Office", printer.id);
    assert_eq!("Office printer", printer.display_name);
    assert_eq!(Some("Second floor".to_string()), printer.location);
    assert!(printer.is_default);
    assert_eq!(PrinterStatus::Idle, printer.status);

    let capabilities = capabilities_of(&group);
    let names: Vec<_> = capabilities.page_media_size_capability.iter().map(|m| m.name).collect();
    assert_eq!(vec![Some(PageMediaSizeName::NorthAmericaLetter), Some(PageMediaSizeName::IsoA4), None], names);
    assert!(capabilities.custom_page_media_size_capability);
    assert_eq!(vec![Duplexing::OneSided, Duplexing::TwoSidedLongEdge], capabilities.duplexing_capability);
    assert_eq!(vec![OutputColor::Color, OutputColor::Grayscale], capabilities.output_color_capability);
    assert!(capabilities.page_orientation_capability.contains(&PageOrientation::ReverseLandscape));
    assert_eq!(Some(99), capabilities.max_copy_count);
    assert_eq!(vec![PageResolution::uniform(300), PageResolution::uniform(599)], capabilities.page_resolution_capability);
    assert_eq!(vec![Collation::Collated, Collation::Uncollated], capabilities.collation_capability);
    assert_eq!(vec![1, 2, 4], capabilities.pages_per_sheet_capability);
    assert!((capabilities.minimum_margins.top - 4.23 * crate::DIPS_PER_MILLIMETER).abs() < 1e-9);
    assert_eq!(0.0, capabilities.minimum_margins.left, "the smallest margin the printer takes");

    assert_eq!(Some("application/pdf"), document_format(&group));
    assert_eq!(Some("image/pwg-raster"), document_format(&printer_group(&["image/pwg-raster", "image/urf"])));
    assert_eq!(None, document_format(&printer_group(&["image/urf"])));
}

#[test]
fn pwg_media_names_give_their_size() {
    assert_eq!(Some(PageMediaSizeName::IsoA4), media_of_pwg_name("iso_a4_210x297mm").unwrap().name);
    let postcard = media_of_pwg_name("custom_postcard_100x148mm").unwrap();
    assert!((postcard.width - 100.0 * crate::DIPS_PER_MILLIMETER).abs() < 1e-9);
    let photo = media_of_pwg_name("oe_photo_3.5x5in").unwrap();
    assert!((photo.height - 480.0).abs() < 1e-9);
    assert!(media_of_pwg_name("na_letter").is_none());
}

#[test]
fn a_ticket_becomes_job_attributes() {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::IsoA4)
        .with_page_orientation(PageOrientation::Landscape)
        .with_copy_count(3);
    ticket.duplexing = Duplexing::TwoSidedShortEdge;
    ticket.output_color = OutputColor::Monochrome;
    ticket.collation = Collation::Uncollated;
    let attributes = job_attributes(&ticket);
    let get = |name: &str| attributes.iter().find(|(n, _)| *n == name).map(|(_, values)| values[0].clone()).unwrap();
    assert_eq!(IppValue::Integer(3), get("copies"));
    assert_eq!(IppValue::keyword("iso_a4_210x297mm"), get("media"));
    assert_eq!(IppValue::keyword("two-sided-short-edge"), get("sides"));
    assert_eq!(IppValue::keyword("bi-level"), get("print-color-mode"));
    assert_eq!(IppValue::keyword("separate-documents-uncollated-copies"), get("multiple-document-handling"));
    assert_eq!(IppValue::Resolution(600, 600, 3), get("printer-resolution"));
    // A landscape custom size is named in portrait.
    let landscape = PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(148.0, 100.0));
    let media = job_attributes(&landscape).into_iter().find(|(n, _)| *n == "media").unwrap().1;
    assert_eq!(Some("custom_100x148mm_100x148mm"), media[0].as_text());
}

#[test]
fn pwg_raster_lines_compress_and_decode() {
    let white = [255u8, 255, 255];
    let mut line = Vec::new();
    for x in 0..300 {
        let red = [x as u8, 0, 0];
        line.extend_from_slice(if (100..103).contains(&x) { &red } else { &white });
    }
    let mut encoded = Vec::new();
    encode_line(&mut encoded, &line, 3);
    assert!(encoded.len() < line.len() / 10, "{} bytes", encoded.len());
    encoded.insert(0, 0);
    let (lines, used) = decode_lines(&encoded, 300, 1, 3);
    assert_eq!(vec![line.clone()], lines);
    assert_eq!(encoded.len(), used);

    let header = PwgPageHeader {
        width: 300,
        height: 4,
        resolution: (300, 300),
        page_size: (72, 1),
        copies: 1,
        duplex: true,
        tumble: false,
        gray: false,
        total_pages: 1,
        media: "na_letter_8.5x11in".into(),
    };
    let mut writer = PwgRasterWriter::new();
    writer.begin_page(&header);
    for _ in 0..3 {
        writer.push_line(&line);
    }
    writer.push_line(&vec![0u8; 900]);
    let document = writer.finish();
    assert_eq!(b"RaS2", &document[..4]);
    let page = &document[4..4 + 1796];
    assert_eq!(page_header(&header), page.to_vec());
    assert!(page.starts_with(b"PwgRaster\0"));
    let at = |offset: usize| u32::from_be_bytes(page[offset..offset + 4].try_into().unwrap());
    assert_eq!((300, 4, 24, 900, 19, 1), (at(372), at(376), at(388), at(392), at(400), at(272)));
    let (lines, used) = decode_lines(&document[4 + 1796..], 300, 4, 3);
    assert_eq!(document.len() - 4 - 1796, used);
    assert_eq!(&line, &lines[2]);
    assert_eq!(vec![0u8; 900], lines[3]);
    assert_eq!(2, document[4 + 1796], "three equal lines share one");
}

#[cfg(all(unix, not(any(target_os = "android", target_os = "ios"))))]
mod spooler {
    use super::*;
    use crate::ipp::spooler::IppSpooler;
    use crate::spooler::IPrintSpooler;
    use crate::tests::support::PlainDocument;
    use crate::{PageRasterizer, PrintJob, PrintJobResult, PrintSettings};
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use std::io::{BufRead, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A server that answers `count` IPP requests as CUPS does for one driverless printer, and
    /// hands each request it got to the test.
    fn serve(count: usize, formats: &'static [&'static str]) -> (u16, mpsc::Receiver<IppMessage>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(count) {
                let mut stream = stream.unwrap();
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim_end().is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let request = IppMessage::decode(&body).unwrap();
                let mut response = IppMessage::request(0, request.request_id);
                match request.code {
                    CUPS_GET_DEFAULT | CUPS_GET_PRINTERS | GET_PRINTER_ATTRIBUTES => {
                        response.groups.push(printer_group(formats));
                    }
                    PRINT_JOB => {
                        response.add(JOB_ATTRIBUTES, "job-id", vec![IppValue::Integer(42)]);
                        response.add(JOB_ATTRIBUTES, "job-state", vec![IppValue::Enum(3)]);
                    }
                    _ => response.code = 0x0501,
                }
                let bytes = response.encode();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n", bytes.len()).unwrap();
                stream.write_all(&bytes).unwrap();
                sender.send(request).unwrap();
            }
        });
        (port, receiver)
    }

    #[test]
    fn the_spooler_lists_the_printers_of_cups_and_prints_pdf() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let (port, requests) = serve(4, &["application/pdf", "image/pwg-raster"]);
        let spooler = IppSpooler::with_endpoint(IppEndpoint::Tcp { host: "127.0.0.1".into(), port });

        let printers = spooler.printers().unwrap();
        assert_eq!(1, printers.len());
        assert!(printers[0].is_default);
        assert_eq!(CUPS_GET_DEFAULT, requests.recv().unwrap().code);
        assert_eq!(CUPS_GET_PRINTERS, requests.recv().unwrap().code);

        // The attributes came with the list: no request for the capabilities.
        let capabilities = spooler.capabilities(&printers[0]).unwrap();
        assert_eq!(Some(99), capabilities.max_copy_count);

        let ticket = PrintTicket::new().with_page_media_size(PageMediaSizeName::IsoA4).with_copy_count(2);
        let job = PrintJob::new("Report", PlainDocument::new(2), PrintSettings::new(None, ticket.clone()));
        let result = spooler.print(&job, &printers[0], &ticket, &PageRasterizer::new());
        assert_eq!(PrintJobResult::Submitted { page_count: 2 }, result);
        let print = requests.recv().unwrap();
        assert_eq!(PRINT_JOB, print.code);
        let operation = print.groups(OPERATION_ATTRIBUTES).next().unwrap();
        assert_eq!(Some("ipp://localhost:631/printers/Office"), operation.text("printer-uri"));
        assert_eq!(Some("application/pdf"), operation.text("document-format"));
        let attributes = print.groups(JOB_ATTRIBUTES).next().unwrap();
        assert_eq!(Some(2), attributes.integer("copies"));
        assert_eq!(Some("iso_a4_210x297mm"), attributes.text("media"));
        assert!(print.data.starts_with(b"%PDF-1.7"));
        // Two pages in the PDF.
        let pdf = crate::tests::pdf_reader::PdfFile::parse(print.data.clone());
        assert_eq!(2, pdf.pages().len());
    }

    #[test]
    fn a_printer_without_pdf_gets_pwg_raster_drawn_on_the_gpu() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        crate::tests::raster_tests::register_test_graphics();
        let (port, requests) = serve(3, &["image/pwg-raster"]);
        let spooler = IppSpooler::with_endpoint(IppEndpoint::Tcp { host: "127.0.0.1".into(), port });
        let printers = spooler.printers().unwrap();
        let _ = requests.recv();
        let _ = requests.recv();

        let mut ticket = PrintTicket::new().with_page_media_size(PageMediaSize::custom(96.0, 48.0));
        ticket.page_resolution = PageResolution::uniform(300);
        let job = PrintJob::new("Raster", PlainDocument::new(1), PrintSettings::new(None, ticket.clone()));
        let result = spooler.print(&job, &printers[0], &ticket, &PageRasterizer::new());
        assert_eq!(PrintJobResult::Submitted { page_count: 1 }, result);
        let print = requests.recv().unwrap();
        let operation = print.groups(OPERATION_ATTRIBUTES).next().unwrap();
        assert_eq!(Some("image/pwg-raster"), operation.text("document-format"));
        assert_eq!(b"RaS2", &print.data[..4]);
        let header = &print.data[4..4 + 1796];
        let at = |offset: usize| u32::from_be_bytes(header[offset..offset + 4].try_into().unwrap());
        // 1 inch by half an inch at 300 DPI.
        assert_eq!((300, 150, 300), (at(372), at(376), at(276)));
        let (lines, _) = decode_lines(&print.data[4 + 1796..], 300, 150, 3);
        assert_eq!(150, lines.len());
    }

    #[test]
    fn a_server_that_is_not_there_fails() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let spooler = IppSpooler::with_endpoint(IppEndpoint::Tcp { host: "127.0.0.1".into(), port });
        assert!(spooler.printers().is_err());
    }
}
