/// The libraries of the desktop that the C and C++ parts may import and the host does not call:
/// OpenGL and GDI of the backend's WGL mode and of Skia's native GL interface, Direct3D 9 of ANGLE's
/// renderer of that version, Uniscribe and the font subsetter, and what ANGLE's debug and system
/// information code links. A library that is not imported is passed over (`/IGNORE:4199`).
const DELAY_LOADED: &[&str] = &[
    "opengl32.dll",
    "gdi32.dll",
    "d3d9.dll",
    "usp10.dll",
    "fontsub.dll",
    "msimg32.dll",
    "comdlg32.dll",
    "dbghelp.dll",
    "dnsapi.dll",
    "setupapi.dll",
];

pub(crate) fn configure() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/APPCONTAINER");
        for library in DELAY_LOADED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
        }
        println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}
