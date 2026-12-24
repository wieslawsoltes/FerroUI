//! The file that keeps the pipelines of a program for its next start (docs/porting/desktop-performance.md, section
//! 9.108). An archive is opened once in a process, so each start here is a process of its own.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSURL};
use objc2_metal::{
    MTLBinaryArchive, MTLBinaryArchiveDescriptor, MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary, MTLPixelFormat,
    MTLRenderPipelineDescriptor,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How many pipelines a started process makes.
const PIPELINES: &str = "FERROUI_ARCHIVE_TEST_PIPELINES";

/// Longer than a program waits before it writes.
const WAIT: Duration = Duration::from_secs(2);

/// The descriptions of `count` pipelines, the same at each start.
fn pipelines(device: &ProtocolObject<dyn MTLDevice>, count: u32) -> Vec<Retained<MTLRenderPipelineDescriptor>> {
    let mut source = String::from(
        "#include <metal_stdlib>\nusing namespace metal;\n\
         vertex float4 corner(uint index [[vertex_id]]) { return float4(index & 1, index >> 1, 0, 1); }\n",
    );
    for index in 0..count {
        source += &format!(
            "fragment float4 colour{index}(float4 at [[position]]) {{ return sin(at * {index}.5) + {index}.25; }}\n"
        );
    }
    let library = device.newLibraryWithSource_options_error(&NSString::from_str(&source), None).expect("the shaders");
    let function = |name: &str| library.newFunctionWithName(&NSString::from_str(name)).expect("a function");
    let corner = function("corner");
    let describe = |index: u32| {
        let descriptor = MTLRenderPipelineDescriptor::new();
        descriptor.setVertexFunction(Some(&corner));
        descriptor.setFragmentFunction(Some(&function(&format!("colour{index}"))));
        // SAFETY: every descriptor has the attachment 0.
        let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        descriptor
    };
    (0..count).map(describe).collect()
}

/// Whether the device keeps pipelines in files, which a virtual one may not.
fn keeps_pipelines(folder: &Path) -> bool {
    let Some(device) = MTLCreateSystemDefaultDevice() else { return false };
    let Ok(archive) = device.newBinaryArchiveWithDescriptor_error(&MTLBinaryArchiveDescriptor::new()) else {
        return false;
    };
    let file = NSURL::fileURLWithPath(&NSString::from_str(&folder.join("own.metallib").to_string_lossy()));
    pipelines(&device, 1).iter().all(|pipeline| archive.addRenderPipelineFunctionsWithDescriptor_error(pipeline).is_ok())
        && archive.serializeToURL_error(&file).is_ok()
}

/// What a started process does: it makes its pipelines as a renderer does, and stays until they are written.
#[test]
fn a_start_makes_its_pipelines() {
    let Some(count) = std::env::var(PIPELINES).ok().and_then(|count| count.parse().ok()) else { return };
    let device = MTLCreateSystemDefaultDevice().expect("a device");
    // Pipelines are kept for a program with libraries of shaders. This table has one, which is of no shader here.
    static TABLE: [u8; 20] = *b"FML1\x01\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0";
    crate::register_metal_libraries(&TABLE);
    assert!(crate::install_default_metal_libraries(), "the pipelines are kept");
    for pipeline in pipelines(&device, count) {
        device.newRenderPipelineStateWithDescriptor_error(&pipeline).expect("a pipeline");
    }
    std::thread::sleep(WAIT);
}

/// The folder of a program, which is empty before its first start.
struct Program(PathBuf);

impl Program {
    fn new(name: &str) -> Option<Self> {
        let folder = std::env::temp_dir().join(format!("ferroui-archive-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("metal-pso")).expect("a folder");
        let program = Self(folder);
        keeps_pipelines(&program.0).then_some(program)
    }

    /// Starts the program with `count` pipelines, and returns the size of the file and when it was written.
    fn start(&self, count: u32) -> (u64, std::time::SystemTime) {
        let begun = Instant::now();
        let output = Command::new(std::env::current_exe().expect("the tests"))
            .args(["--exact", "shader_archive_tests::a_start_makes_its_pipelines"])
            .env(PIPELINES, count.to_string())
            .env("FERROUI_SHADER_CACHE_DIR", &self.0)
            .env_remove("FERROUI_SHADER_CACHE")
            .env_remove("FERROUI_METAL_LIBRARIES")
            .env_remove("MTL_SHADER_CACHE_DISABLE")
            .output()
            .expect("a start");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        assert!(begun.elapsed() >= WAIT, "the start made its pipelines");
        let file = self.file().metadata().expect("the file of the pipelines");
        (file.len(), file.modified().expect("a time"))
    }

    fn files(&self) -> Vec<PathBuf> {
        let folder = std::fs::read_dir(self.0.join("metal-pso")).expect("the folder");
        folder.map(|file| file.expect("a file").path()).collect()
    }

    fn file(&self) -> PathBuf {
        let is_archive = |file: &PathBuf| file.file_name().is_some_and(|name| name.to_string_lossy().starts_with("pso-"));
        self.files().into_iter().find(is_archive).expect("the file of the pipelines")
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Metal writes all of an archive again with each pipeline that is added to one it has read: a program that adds what
/// is there already doubles its file with each start.
#[test]
fn a_start_adds_only_pipelines_that_are_new() {
    let Some(program) = Program::new("new") else { return };
    let (first, written) = program.start(24);
    assert_eq!(program.start(24), (first, written), "a start without a new pipeline writes nothing");
    let sizes: Vec<u64> = (25..30).map(|count| program.start(count).0).collect();
    assert!(sizes[4] < 4 * first, "{first} bytes became {sizes:?} with five new pipelines");
    assert_eq!(program.files().len(), 1, "nothing else is left: {:?}", program.files());
}

/// A file that has become too large is not read, and the pipelines of the program take its place.
#[test]
fn a_large_file_is_begun_anew() {
    let Some(program) = Program::new("large") else { return };
    let (first, _) = program.start(4);
    let file = program.file();
    std::fs::File::options().write(true).open(&file).expect("the file").set_len(5 << 20).expect("a larger file");
    let (size, _) = program.start(4);
    assert!(size < 2 * first, "{size} bytes in place of {first}");
}
