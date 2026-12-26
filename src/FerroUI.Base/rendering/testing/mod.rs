//! Test doubles for the render contracts: a platform drawing context that
//! records what is drawn, render targets and a render interface built on
//! it. Available to tests of this crate and, with the `testing` feature, to
//! other crates.

pub use ferroui_rendering_contracts::rendering::testing::{
    DrawingLog, ManualRenderLoop, MockDrawingContextImpl, MockDrawingContextLayerImpl, MockGeometryImpl,
    MockGlyphRunImpl, MockPlatformRenderInterface, MockPlatformRenderInterfaceContext, MockRegion, MockRenderTarget,
    MockRenderTargetBitmapImpl, MockStreamGeometryBuilder, MockStreamGeometryImpl,
};

use crate::media::BoxShadow;
use crate::rendering::composition::drawing::{
    DrawBitmapPayload, DrawCustomPayload, DrawEllipsePayload, DrawGeometryPayload, DrawGlyphRunPayload, DrawScene3DPayload,
    DrawLinePayload, DrawRectanglePayload, PushClipPayload, PushCompositingLayerPayload, PushEffectPayload, PushGeometryClipPayload,
    PushOpacityMaskPayload, PushOpacityPayload, PushRenderOptionsPayload, PushTextOptionsPayload, PushTransformPayload,
    RenderDataOpcode, RenderDataReader, RenderDataStream,
};

/// The opcodes recorded in a stream, in order (decoded with the payload
/// sizes, so that a test can state the operations it expects).
pub fn recorded_opcodes(stream: &RenderDataStream) -> Vec<RenderDataOpcode> {
    let mut reader = RenderDataReader::new(stream.opcodes());
    let mut opcodes = Vec::new();
    while !reader.is_at_end() {
        let opcode = reader.peek::<RenderDataOpcode>();
        match opcode {
            RenderDataOpcode::DrawLine => drop(reader.read_payload::<DrawLinePayload>()),
            RenderDataOpcode::DrawRectangle => {
                let payload = reader.read_payload::<DrawRectanglePayload>();
                for _ in 0..payload.box_shadow_count {
                    reader.read::<BoxShadow>();
                }
            }
            RenderDataOpcode::DrawEllipse => drop(reader.read_payload::<DrawEllipsePayload>()),
            RenderDataOpcode::DrawGeometry => drop(reader.read_payload::<DrawGeometryPayload>()),
            RenderDataOpcode::DrawGlyphRun => drop(reader.read_payload::<DrawGlyphRunPayload>()),
            RenderDataOpcode::DrawBitmap => drop(reader.read_payload::<DrawBitmapPayload>()),
            RenderDataOpcode::DrawCustom => drop(reader.read_payload::<DrawCustomPayload>()),
            RenderDataOpcode::DrawScene3D => drop(reader.read_payload::<DrawScene3DPayload>()),
            RenderDataOpcode::PushClip => drop(reader.read_payload::<PushClipPayload>()),
            RenderDataOpcode::PushGeometryClip => drop(reader.read_payload::<PushGeometryClipPayload>()),
            RenderDataOpcode::PushOpacity => drop(reader.read_payload::<PushOpacityPayload>()),
            RenderDataOpcode::PushCompositingLayer => drop(reader.read_payload::<PushCompositingLayerPayload>()),
            RenderDataOpcode::PushOpacityMask => drop(reader.read_payload::<PushOpacityMaskPayload>()),
            RenderDataOpcode::PushTransform => drop(reader.read_payload::<PushTransformPayload>()),
            RenderDataOpcode::PushRenderOptions => drop(reader.read_payload::<PushRenderOptionsPayload>()),
            RenderDataOpcode::PushTextOptions => drop(reader.read_payload::<PushTextOptionsPayload>()),
            RenderDataOpcode::PushEffect => drop(reader.read_payload::<PushEffectPayload>()),
            RenderDataOpcode::Pop => drop(reader.read::<RenderDataOpcode>()),
            RenderDataOpcode::Invalid => panic!("the stream holds an invalid opcode"),
        }
        opcodes.push(opcode);
    }
    opcodes
}
