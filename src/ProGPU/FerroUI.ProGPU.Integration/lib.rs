//! `AppBuilder` integration extensions for the standalone `ferroui-progpu` and
//! `ferroui-progpu-rust` backends.

#[cfg(feature = "progpu")]
pub mod progpu {
    use ferroui_controls::AppBuilder;

    /// The ProGPU backend in the application builder.
    pub trait ProGpuApplicationExtensions {
        /// Draws the application with the ProGPU backend and lays its text out with the text stack
        /// of the engine.
        fn use_progpu(&self) -> AppBuilder;

        /// Draws the application with the ProGPU backend and shapes text using the pure-Rust
        /// `DirectOpenTypeTextShaper`.
        fn use_progpu_direct_ot(&self) -> AppBuilder;
    }

    impl ProGpuApplicationExtensions for AppBuilder {
        fn use_progpu(&self) -> AppBuilder {
            #[cfg(feature = "simulated-typefaces")]
            ferroui_base::media::register_typeface_simulator(ferroui_progpu::typeface_simulator_of);
            self.use_rendering_subsystem(ferroui_progpu::initialize, "ProGPU")
                .use_text_shaping_subsystem(ferroui_progpu::initialize_text_shaping, "ProGPU")
        }

        fn use_progpu_direct_ot(&self) -> AppBuilder {
            #[cfg(feature = "simulated-typefaces")]
            ferroui_base::media::register_typeface_simulator(ferroui_progpu::typeface_simulator_of);
            self.use_rendering_subsystem(ferroui_progpu::initialize, "ProGPU")
                .use_text_shaping_subsystem(
                    ferroui_progpu::initialize_direct_ot_text_shaping,
                    "ProGPU-DirectOT",
                )
        }
    }
}

#[cfg(feature = "progpu")]
pub use progpu::ProGpuApplicationExtensions;

#[cfg(feature = "progpu-rust")]
pub mod progpu_rust {
    use ferroui_controls::AppBuilder;

    /// Pure-Rust ProGPU backend extension on [`AppBuilder`].
    pub trait ProGpuRustApplicationExtensions {
        /// Draws the application with the pure-Rust `ProGPU.Rust` backend.
        fn use_progpu_rust(&self) -> AppBuilder;

        /// Draws the application with the pure-Rust `ProGPU.Rust` backend and shapes text using
        /// `DirectOpenTypeTextShaper`.
        fn use_progpu_rust_direct_ot(&self) -> AppBuilder;
    }

    impl ProGpuRustApplicationExtensions for AppBuilder {
        fn use_progpu_rust(&self) -> AppBuilder {
            self.use_rendering_subsystem(ferroui_progpu_rust::initialize, "ProGPU.Rust")
                .use_text_shaping_subsystem(
                    ferroui_progpu_rust::initialize_text_shaping,
                    "ProGPU.Rust",
                )
        }

        fn use_progpu_rust_direct_ot(&self) -> AppBuilder {
            self.use_rendering_subsystem(ferroui_progpu_rust::initialize, "ProGPU.Rust")
                .use_text_shaping_subsystem(
                    ferroui_progpu_rust::initialize_direct_ot_text_shaping,
                    "ProGPU.Rust-DirectOT",
                )
        }
    }
}

#[cfg(feature = "progpu-rust")]
pub use progpu_rust::ProGpuRustApplicationExtensions;
