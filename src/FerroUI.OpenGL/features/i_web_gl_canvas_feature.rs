use wasm_bindgen::JsValue;

/// A feature of a platform graphics context that is the WebGL2 context of a
/// canvas: the canvas.
///
/// The OpenGL contracts hand out the entry points of a context as the
/// functions of a C library (in a web page: the WebGL emulation of the
/// module). Renderers such as `vello_gpu` call the context of the page
/// itself, which they get from its canvas; a context that is one hands the
/// canvas out here, beside its `IGlContext`.
pub trait IWebGlCanvasFeature {
    /// The canvas the context was created for: an `HTMLCanvasElement`, or
    /// an `OffscreenCanvas` on the worker it was transferred to. An object
    /// of the thread that asks.
    fn canvas(&self) -> JsValue;
}
