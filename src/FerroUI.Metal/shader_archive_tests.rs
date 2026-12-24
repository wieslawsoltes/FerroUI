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
use std::time::{Duration, Instant, SystemTime};

/// How many pipelines a started process makes.
const PIPELINES: &str = "FERROUI_ARCHIVE_TEST_PIPELINES";

/// Longer than a program waits before it writes.
const WAIT: Duration = Duration::from_millis(1500);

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

    /// Starts the program with `count` pipelines, and returns its files after that.
    fn start(&self, count: u32) -> Vec<Archive> {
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
        let (said, failed) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success(), "{}: {said}{failed}", output.status);
        assert!(begun.elapsed() >= WAIT, "the start made its pipelines");
        self.files()
    }

    fn files(&self) -> Vec<Archive> {
        let folder = std::fs::read_dir(self.0.join("metal-pso")).expect("the folder");
        let mut files: Vec<Archive> = folder
            .map(|file| {
                let file = file.expect("a file");
                let metadata = file.metadata().expect("its size");
                Archive { path: file.path(), size: metadata.len(), written: metadata.modified().expect("a time") }
            })
            .collect();
        files.sort_by(|a, b| a.written.cmp(&b.written));
        files
    }
}

/// A file of kept pipelines.
#[derive(Clone, Debug, PartialEq)]
struct Archive {
    path: PathBuf,
    size: u64,
    written: SystemTime,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A start reads what the ones before it kept, and writes only what is new, into a file of its own: Metal writes all of
/// an archive again with each pipeline that is added to one it has read, or fails to.
#[test]
fn a_start_adds_only_pipelines_that_are_new() {
    let Some(program) = Program::new("new") else { return };
    let mut files = program.start(24);
    assert_eq!(files.len(), 1, "{files:?}");
    let first = files[0].size;
    assert_eq!(program.start(24), files, "a start without a new pipeline writes nothing");
    for count in 25..31 {
        let after = program.start(count);
        assert_eq!(after.len(), files.len() + 1, "one new pipeline is one new file: {after:?}");
        assert_eq!(after[..files.len()], files[..], "the files before it stay");
        assert!(after[files.len()].size < first / 4, "it has the new pipeline alone: {after:?}");
        files = after;
    }
    assert_eq!(program.start(30), files, "each is found in the file it is in");
    // Eight files are not opened, and the pipelines of the start take their place.
    assert_eq!(program.start(31).len(), 8);
    let after = program.start(31);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].path == files[0].path && after[0].size < 2 * first, "{after:?}");
    assert_eq!(program.start(31), after);
}

/// A file that has become too large is not read, and the pipelines of the program take its place.
#[test]
fn a_large_file_is_begun_anew() {
    let Some(program) = Program::new("large") else { return };
    let first = program.start(4);
    let file = std::fs::File::options().write(true).open(&first[0].path).expect("the file");
    file.set_len(5 << 20).expect("a larger file");
    let after = program.start(4);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].size < 2 * first[0].size, "{after:?} in place of {first:?}");
}

/// A file that Metal cannot read is written again.
#[test]
fn a_broken_file_is_begun_anew() {
    let Some(program) = Program::new("broken") else { return };
    let first = program.start(4);
    std::fs::write(&first[0].path, b"not an archive").expect("the file");
    let after = program.start(4);
    assert!(after.len() == 1 && after[0].size > first[0].size / 2, "{after:?} in place of {first:?}");
    assert_eq!(program.start(4), after);
}
