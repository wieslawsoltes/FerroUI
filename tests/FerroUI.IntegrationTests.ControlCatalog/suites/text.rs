//! Suite 3: Text & Rich Editing Controls — TextBox, AutoCompleteBox, AutoSuggestBox,
//! RichEditBox, RichTextBlock, MarkdownTextBlock, TextBlock, Label, FerroEdit, FerroBoard, PdfView.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("text", "textbox_typing_selection_and_editing", |c| {
        c.navigate("TextBox")?;
        c.step("Focus editable TextBox and type text", |s| {
            // Find any visible enabled TextBox on the page (ignoring SearchBox).
            let boxes = s.find_all(&by::type_name("TextBox").visible().enabled())?;
            if let Some(tb) = boxes.into_iter().find(|e| {
                e.name.as_deref() != Some("SearchBox")
                    && !e.bounds.is_empty()
                    && e.bounds.y > 70.0
            }) {
                let p = tb.bounds.center();
                s.mouse().click_at(p.x, p.y).perform()?;
                s.keyboard()
                    .chord("Ctrl+A")
                    .type_text("FerroUI Automation 2026")
                    .perform()?;
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("20_textbox"), "TextBox editing", 5)?;
        c.record_video_frame("TextBox Editing", 300);
        Ok(())
    });

    ctx.run_case("text", "autocomplete_and_autosuggest", |c| {
        for page in ["AutoCompleteBox", "AutoSuggestBox"] {
            c.navigate(page)?;
            c.step(&format!("Type into {page}"), |s| {
                let candidates = s.find_all(&by::type_name("TextBox").visible().enabled())?;
                if let Some(tb) = candidates
                    .into_iter()
                    .find(|e| e.name.as_deref() != Some("SearchBox") && e.bounds.y > 80.0)
                {
                    let p = tb.bounds.center();
                    s.mouse().click_at(p.x, p.y).perform()?;
                    s.keyboard().type_text("Al").press("Down").perform()?;
                }
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        Ok(())
    });

    ctx.run_case("text", "rich_text_markdown_ferroedit_ferroboard_pdf", |c| {
        for page in [
            "RichEditBox",
            "RichTextBlock",
            "MarkdownTextBlock",
            "TextBlock",
            "Label",
            "FerroEdit",
            "FerroBoard",
            "PdfView",
        ] {
            c.navigate(page)?;
            c.step(&format!("Scroll and verify {page}"), |s| {
                if let Some(sv) = s.find(by::type_name("ScrollViewer").visible()).try_first()? {
                    let _ = s.mouse().wheel_at(sv.bounds.center(), 0.0, -120.0).perform();
                }
                Ok(())
            })?;
            let save_name = match page {
                "MarkdownTextBlock" => Some("21_markdown"),
                "FerroEdit" => Some("22_ferroedit"),
                "PdfView" => Some("23_pdfview"),
                _ => None,
            };
            c.capture_and_verify(save_name, page, 4)?;
            if page == "FerroEdit" || page == "PdfView" {
                c.record_video_frame(format!("Text: {page}"), 300);
            }
        }
        Ok(())
    });
}
