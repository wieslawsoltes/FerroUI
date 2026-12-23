use crate::PreviewStageImage;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

pub(super) fn include(report: &mut Value, images: Option<(PreviewStageImage, PreviewStageImage)>) {
    if let Some((before, after)) = images {
        report["comparison"] = json!({"before":image(before),"after":image(after)});
    }
}

fn image(image: PreviewStageImage) -> Value {
    json!({"png":STANDARD.encode(image.png),"width":image.pixel_width,"height":image.pixel_height})
}
