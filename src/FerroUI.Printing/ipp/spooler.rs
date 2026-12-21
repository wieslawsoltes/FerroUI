//! The spooler of macOS and Linux: IPP to the local CUPS server, and through it to the printers
//! it has, driverless IPP Everywhere printers among them.

use super::http::IppEndpoint;
use super::mapping::{capabilities_of, document_format, is_local, job_attributes, printer_of, uri, PRINTER_ATTRIBUTES};
use super::message::{
    IppGroup, IppMessage, IppValue, CUPS_GET_DEFAULT, CUPS_GET_PRINTERS, GET_PRINTER_ATTRIBUTES, JOB_ATTRIBUTES,
    OPERATION_ATTRIBUTES, PRINTER_ATTRIBUTES as PRINTER_GROUP, PRINT_JOB, TAG_KEYWORD, TAG_MIME_TYPE, TAG_NAME,
};
use super::pwg_raster::{PwgPageHeader, PwgRasterWriter};
use crate::page_rasterizer::{PageBand, PageRasterizer};
use crate::page_recording::record_page;
use crate::pdf::{PdfDocumentWriter, PdfOptions};
use crate::print_capabilities::PrintCapabilities;
use crate::print_job::{PrintError, PrintJob, PrintJobResult};
use crate::print_ticket::{OutputColor, PageResolution, PrintTicket, DIPS_PER_INCH};
use crate::printer_info::PrinterInfo;
use crate::spooler::IPrintSpooler;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;

/// The spooler: see the module.
pub(crate) struct IppSpooler {
    endpoint: IppEndpoint,
    request_id: Cell<u32>,
    attributes: RefCell<HashMap<String, IppGroup>>,
}

impl IppSpooler {
    /// The spooler of the local CUPS server.
    pub(crate) fn new() -> Self {
        Self::with_endpoint(IppEndpoint::local_cups())
    }

    pub(crate) fn with_endpoint(endpoint: IppEndpoint) -> Self {
        Self { endpoint, request_id: Cell::new(1), attributes: RefCell::new(HashMap::new()) }
    }

    fn next_request_id(&self) -> u32 {
        let id = self.request_id.get();
        self.request_id.set(id.wrapping_add(1).max(1));
        id
    }

    /// Sends a request to the resource of `printer_uri` (the server's root for `None`).
    fn send(&self, printer_uri: Option<&str>, request: &IppMessage) -> io::Result<IppMessage> {
        let (endpoint, path) = match printer_uri {
            Some(printer) if !is_local(printer) => {
                IppEndpoint::from_uri(printer).ok_or_else(|| io::Error::other(format!("the printer '{printer}' is not reached over IPP")))?
            }
            Some(printer) => (self.endpoint.clone(), printer.split("://").nth(1).and_then(|rest| rest.find('/').map(|at| rest[at..].to_string())).unwrap_or_else(|| "/".to_string())),
            None => (self.endpoint.clone(), "/".to_string()),
        };
        let response = IppMessage::decode(&endpoint.post(&path, &request.encode())?)?;
        if !response.is_success() {
            return Err(io::Error::other(format!("the IPP server answered status 0x{:04x}", response.code)));
        }
        Ok(response)
    }

    fn requested_attributes() -> Vec<IppValue> {
        PRINTER_ATTRIBUTES.iter().map(|name| IppValue::keyword(name)).collect()
    }

    /// The attributes of a printer, asked once and kept.
    fn printer_attributes(&self, printer: &PrinterInfo) -> io::Result<IppGroup> {
        if let Some(group) = self.attributes.borrow().get(&printer.id) {
            return Ok(group.clone());
        }
        let mut request = IppMessage::request(GET_PRINTER_ATTRIBUTES, self.next_request_id());
        request.add(OPERATION_ATTRIBUTES, "printer-uri", vec![uri(&printer.id)]);
        request.add(OPERATION_ATTRIBUTES, "requested-attributes", Self::requested_attributes());
        let response = self.send(Some(&printer.id), &request)?;
        let group = response
            .groups(PRINTER_GROUP)
            .next()
            .cloned()
            .ok_or_else(|| io::Error::other("the printer sent no attributes"))?;
        self.attributes.borrow_mut().insert(printer.id.clone(), group.clone());
        Ok(group)
    }

    /// The document of a job: PDF, or PWG raster drawn on the GPU.
    fn document(
        &self,
        job: &PrintJob,
        ticket: &PrintTicket,
        format: &str,
        attributes: &IppGroup,
        rasterizer: &PageRasterizer,
    ) -> Result<(Vec<u8>, usize), PrintJobResult> {
        if format == "application/pdf" {
            let mut writer = PdfDocumentWriter::new(PdfOptions {
                title: Some(job.name().to_string()),
                output_color: ticket.output_color,
                ..PdfOptions::default()
            });
            let count = job.spool_pages(ticket, |_, page| {
                writer.add_page(&record_page(page, ticket));
                Ok(())
            })?;
            return Ok((writer.finish(), count));
        }

        // PWG raster at a resolution the printer has, nearest to the ticket's.
        let capabilities = capabilities_of(attributes);
        let mut raster_ticket = ticket.clone();
        if let Some(resolution) = capabilities.page_resolution_capability.iter().min_by_key(|r| {
            (i64::from(r.x) - i64::from(ticket.page_resolution.x)).abs()
        }) {
            raster_ticket.page_resolution = *resolution;
        }
        let gray = ticket.output_color != OutputColor::Color;
        let selected = job.document().paginate(ticket).count();
        let total = ticket.selected_pages(selected).len() as u32;
        let mut writer = PwgRasterWriter::new();
        let count = job.spool_pages(ticket, |_, page| {
            let (width, height) = PageRasterizer::page_pixel_size(page, &raster_ticket);
            let PageResolution { x, y } = raster_ticket.page_resolution;
            writer.begin_page(&PwgPageHeader {
                width,
                height,
                resolution: (x, y),
                page_size: (
                    (page.page_size.width / DIPS_PER_INCH * 72.0).round() as u32,
                    (page.page_size.height / DIPS_PER_INCH * 72.0).round() as u32,
                ),
                copies: 1,
                duplex: ticket.duplexing != crate::Duplexing::OneSided,
                tumble: ticket.duplexing == crate::Duplexing::TwoSidedShortEdge,
                gray,
                total_pages: total,
                media: ticket.page_media_size.pwg_name(),
            });
            // A row of bands is assembled into whole lines.
            let row_bytes = width as usize * if gray { 1 } else { 3 };
            let mut row: Vec<u8> = Vec::new();
            rasterizer.render_page(page, &raster_ticket, &mut |band: &PageBand<'_>| {
                let lines = band.rect.height as usize;
                if band.rect.x == 0 {
                    row = vec![0; row_bytes * lines];
                }
                let rgb = band.to_rgb();
                let band_width = band.rect.width as usize;
                for line in 0..lines {
                    for column in 0..band_width {
                        let source = &rgb[(line * band_width + column) * 3..(line * band_width + column) * 3 + 3];
                        let x = band.rect.x as usize + column;
                        if gray {
                            let luminance =
                                0.2126 * f64::from(source[0]) + 0.7152 * f64::from(source[1]) + 0.0722 * f64::from(source[2]);
                            row[line * row_bytes + x] = luminance.round().clamp(0.0, 255.0) as u8;
                        } else {
                            row[line * row_bytes + x * 3..line * row_bytes + x * 3 + 3].copy_from_slice(source);
                        }
                    }
                }
                if band.rect.x + band.rect.width >= width {
                    for line in row.chunks_exact(row_bytes) {
                        writer.push_line(line);
                    }
                }
                Ok(())
            })
        })?;
        Ok((writer.finish(), count))
    }
}

impl IPrintSpooler for IppSpooler {
    fn printers(&self) -> io::Result<Vec<PrinterInfo>> {
        let mut request = IppMessage::request(CUPS_GET_DEFAULT, self.next_request_id());
        request.add(OPERATION_ATTRIBUTES, "requested-attributes", vec![IppValue::keyword("printer-name")]);
        let default = self
            .send(None, &request)
            .ok()
            .and_then(|response| response.groups(PRINTER_GROUP).next().and_then(|group| group.text("printer-name").map(str::to_string)));

        let mut request = IppMessage::request(CUPS_GET_PRINTERS, self.next_request_id());
        request.add(OPERATION_ATTRIBUTES, "requested-attributes", Self::requested_attributes());
        let response = self.send(None, &request)?;
        let mut printers = Vec::new();
        let mut attributes = self.attributes.borrow_mut();
        for group in response.groups(PRINTER_GROUP) {
            if let Some(printer) = printer_of(group, default.as_deref()) {
                attributes.insert(printer.id.clone(), group.clone());
                printers.push(printer);
            }
        }
        Ok(printers)
    }

    fn capabilities(&self, printer: &PrinterInfo) -> io::Result<PrintCapabilities> {
        Ok(capabilities_of(&self.printer_attributes(printer)?))
    }

    fn print(&self, job: &PrintJob, printer: &PrinterInfo, ticket: &PrintTicket, rasterizer: &PageRasterizer) -> PrintJobResult {
        let attributes = match self.printer_attributes(printer) {
            Ok(attributes) => attributes,
            Err(error) => return PrintJobResult::Failed(PrintError::Printer(error.to_string())),
        };
        let Some(format) = document_format(&attributes) else {
            return PrintJobResult::Failed(PrintError::Printer(format!(
                "the printer '{}' takes neither PDF nor PWG raster",
                printer.display_name
            )));
        };
        let (document, page_count) = match self.document(job, ticket, format, &attributes, rasterizer) {
            Ok(document) => document,
            Err(result) => return result,
        };
        if job.is_cancellation_requested() {
            return PrintJobResult::Canceled;
        }
        let mut request = IppMessage::request(PRINT_JOB, self.next_request_id());
        request.add(OPERATION_ATTRIBUTES, "printer-uri", vec![uri(&printer.id)]);
        let user = std::env::var("USER").unwrap_or_else(|_| "ferroui".to_string());
        request.add(OPERATION_ATTRIBUTES, "requesting-user-name", vec![IppValue::Text(TAG_NAME, user)]);
        request.add(OPERATION_ATTRIBUTES, "job-name", vec![IppValue::Text(TAG_NAME, job.name().to_string())]);
        request.add(OPERATION_ATTRIBUTES, "document-format", vec![IppValue::Text(TAG_MIME_TYPE, format.to_string())]);
        for (name, values) in job_attributes(ticket) {
            // The printer's own values are sent; a keyword it does not list is left to its default.
            if let Some(IppValue::Text(TAG_KEYWORD, keyword)) = values.first() {
                let supported = attributes.texts(&format!("{name}-supported"));
                if !supported.is_empty() && !supported.contains(&keyword.as_str()) {
                    continue;
                }
            }
            request.add(JOB_ATTRIBUTES, name, values);
        }
        request.data = document;
        match self.send(Some(&printer.id), &request) {
            Ok(_) => PrintJobResult::Submitted { page_count },
            Err(error) => PrintJobResult::Failed(PrintError::Printer(error.to_string())),
        }
    }
}
