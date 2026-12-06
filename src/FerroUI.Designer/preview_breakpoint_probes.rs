//! Derive three viewport comparisons from an authored boundary and accepted stage metrics.
use crate::{PreviewStageInfo, PreviewStageLayout, PreviewStageMatrixSize};
use ferroui_base::Size;

const MIN_VIEWPORT: f64 = 1.0;
const MAX_VIEWPORT: f64 = 16_384.0;

pub(crate) fn sizes(
    stage: &PreviewStageInfo,
    property: &str,
    threshold: f64,
    measured: Option<Size>,
) -> Result<Vec<PreviewStageMatrixSize>, String> {
    if stage.configuration.layout != PreviewStageLayout::Fixed {
        return Err("Use a fixed viewport before comparing a breakpoint".into());
    }
    let stage_size = Size::new(
        stage.configuration.environment.width,
        stage.configuration.environment.height,
    );
    let (width, boundary) = match property {
        "MinWindowWidth" => (true, threshold),
        "MinWindowHeight" => (false, threshold),
        "MinWidth" | "MaxWidth" => (
            true,
            stage_size.width + threshold - control_size(measured)?.width,
        ),
        "MinHeight" | "MaxHeight" => (
            false,
            stage_size.height + threshold - control_size(measured)?.height,
        ),
        "MinRatio" | "MaxRatio" => {
            let control = control_size(measured)?;
            (
                true,
                stage_size.width + threshold * control.height - control.width,
            )
        }
        _ => return Err("This field does not define a breakpoint boundary".into()),
    };
    if !threshold.is_finite()
        || threshold <= 0.0
        || !boundary.is_finite()
        || boundary <= MIN_VIEWPORT
        || boundary >= MAX_VIEWPORT
    {
        return Err("This boundary leaves no valid stage size on both sides".into());
    }
    Ok([
        ("Below", (boundary - 1.0).max(MIN_VIEWPORT)),
        ("At", boundary),
        ("Above", (boundary + 1.0).min(MAX_VIEWPORT)),
    ]
    .into_iter()
    .map(|(name, size)| {
        let (width, height) = if width {
            (size, stage_size.height)
        } else {
            (stage_size.width, size)
        };
        PreviewStageMatrixSize {
            name: name.into(),
            width,
            height,
        }
    })
    .collect())
}

fn control_size(size: Option<Size>) -> Result<Size, String> {
    size.filter(|size| {
        size.width.is_finite() && size.width > 0.0 && size.height.is_finite() && size.height > 0.0
    })
    .ok_or_else(|| "Render the rule's source control before comparing its boundary".into())
}
