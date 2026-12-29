use crate::server::ServerObjectId;
use ferroui_rendering_contracts::media::Color;

/// What a XAML composition brush sends to its server side with each batch:
/// its fallback colour, the composition brush it paints with and the ids of
/// the XAML lights that target it.
pub struct XamlBrushChanges {
    pub fallback_color: Color,
    pub composition_brush: Option<ServerObjectId>,
    pub light_target_ids: Vec<String>,
    pub needs_transparent_window: bool,
}
