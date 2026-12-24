//! Video recording with live annotations: lossless APNG (zero external tools), PNG frame
//! sequences, and optional `ffmpeg` MP4/WebM muxing.

use crate::annotation::{Annotation, ImageBuffer, Rgba};
use crate::error::{AutomationError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Output container format for [`VideoRecorder`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoFormat {
    /// Lossless Animated PNG (plays natively in Chrome, Safari, Firefox, Preview, VS Code, HTML reports).
    #[default]
    Apng,
    /// Numbered PNG frames + `timeline.json` manifest in a directory.
    FrameSequence,
    /// H.264 MP4 encoded via `ffmpeg` (falls back to APNG if `ffmpeg` is not installed).
    Mp4OrApng,
}

/// Recorded frame metadata stored alongside frame pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoFrameMeta {
    pub index: usize,
    pub delay_ms: u16,
    pub label: Option<String>,
}

/// Summary returned when finishing a recording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoArtifact {
    pub path: PathBuf,
    pub format: VideoFormat,
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub total_duration_ms: u64,
}

/// Accumulates screenshots + optional annotations and exports a playable video.
pub struct VideoRecorder {
    title: String,
    width: u32,
    height: u32,
    frames: Vec<(ImageBuffer, VideoFrameMeta)>,
    hud_banner: bool,
}

impl VideoRecorder {
    /// Starts a new in-memory video recorder. Frame dimensions lock to the first frame pushed.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 0,
            height: 0,
            frames: Vec::new(),
            hud_banner: true,
        }
    }

    /// Enables or disables the automatic bottom HUD banner (`title | frame | label`).
    pub fn with_hud_banner(mut self, enabled: bool) -> Self {
        self.hud_banner = enabled;
        self
    }

    /// Number of captured frames so far.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Appends a frame with optional step label, delay, and visual annotations.
    /// If subsequent frames have different dimensions (e.g. after a window resize), they are
    /// centered/letterboxed onto the recorder's canvas dimensions so APNG/video encoding never fails.
    pub fn push_frame(
        &mut self,
        mut image: ImageBuffer,
        delay_ms: u16,
        label: Option<String>,
        annotations: &[Annotation],
        scale: f64,
    ) {
        if !annotations.is_empty() {
            image.apply_annotations(annotations, scale);
        }
        let idx = self.frames.len();
        if self.hud_banner {
            let banner_text = match &label {
                Some(l) if !l.is_empty() => format!("{} | #{} | {}", self.title, idx + 1, l),
                _ => format!("{} | #{}", self.title, idx + 1),
            };
            image.apply_annotations(
                &[Annotation::Banner {
                    text: banner_text,
                    bottom: true,
                    background: Rgba::new(15, 23, 42, 220),
                    foreground: Rgba::WHITE,
                }],
                1.0,
            );
        }
        if self.width == 0 || self.height == 0 {
            self.width = image.width;
            self.height = image.height;
        } else if image.width != self.width || image.height != self.height {
            image = fit_to_canvas(&image, self.width, self.height);
        }
        self.frames.push((
            image,
            VideoFrameMeta {
                index: idx,
                delay_ms: delay_ms.max(20),
                label,
            },
        ));
    }

    /// Encodes all recorded frames into lossless APNG bytes in memory.
    pub fn encode_apng(&self) -> Result<Vec<u8>> {
        if self.frames.is_empty() {
            return Err(AutomationError::invalid_input(
                "cannot encode video: zero frames recorded",
            ));
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .set_animated(self.frames.len() as u32, 0)
                .map_err(|e| AutomationError::io(format!("APNG header failed: {e}")))?;
            encoder
                .set_frame_delay(self.frames[0].1.delay_ms, 1000)
                .map_err(|e| AutomationError::io(format!("APNG frame delay failed: {e}")))?;
            let mut writer = encoder
                .write_header()
                .map_err(|e| AutomationError::io(format!("APNG write_header failed: {e}")))?;
            for (img, meta) in &self.frames {
                writer
                    .set_frame_delay(meta.delay_ms, 1000)
                    .map_err(|e| AutomationError::io(format!("APNG set_frame_delay failed: {e}")))?;
                writer
                    .write_image_data(&img.pixels)
                    .map_err(|e| AutomationError::io(format!("APNG write_image_data failed: {e}")))?;
            }
        }
        Ok(out)
    }

    /// Saves the recording to disk in the requested [`VideoFormat`].
    pub fn save(&self, path: impl AsRef<Path>, format: VideoFormat) -> Result<VideoArtifact> {
        let path = path.as_ref();
        let total_duration_ms: u64 = self.frames.iter().map(|(_, m)| u64::from(m.delay_ms)).sum();
        match format {
            VideoFormat::Apng => {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                let bytes = self.encode_apng()?;
                std::fs::write(path, bytes)?;
                Ok(VideoArtifact {
                    path: path.to_path_buf(),
                    format: VideoFormat::Apng,
                    width: self.width,
                    height: self.height,
                    frame_count: self.frames.len(),
                    total_duration_ms,
                })
            }
            VideoFormat::FrameSequence => {
                std::fs::create_dir_all(path)?;
                let mut metas = Vec::with_capacity(self.frames.len());
                for (img, meta) in &self.frames {
                    let frame_path = path.join(format!("frame_{:05}.png", meta.index));
                    img.save_png(&frame_path)?;
                    metas.push(meta.clone());
                }
                let manifest = serde_json::to_string_pretty(&metas)?;
                std::fs::write(path.join("timeline.json"), manifest)?;
                Ok(VideoArtifact {
                    path: path.to_path_buf(),
                    format: VideoFormat::FrameSequence,
                    width: self.width,
                    height: self.height,
                    frame_count: self.frames.len(),
                    total_duration_ms,
                })
            }
            VideoFormat::Mp4OrApng => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Ok(artifact) = self.try_save_mp4_ffmpeg(path, total_duration_ms) {
                        return Ok(artifact);
                    }
                }
                let fallback = path.with_extension("apng");
                self.save(&fallback, VideoFormat::Apng)
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn try_save_mp4_ffmpeg(&self, output: &Path, total_duration_ms: u64) -> Result<VideoArtifact> {
        use std::process::{Command, Stdio};
        if self.frames.is_empty() {
            return Err(AutomationError::invalid_input("zero frames"));
        }
        let check = Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !matches!(check, Ok(s) if s.success()) {
            return Err(AutomationError::unsupported("ffmpeg not available"));
        }
        let temp_dir = output.with_extension("frames_tmp");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir)?;
        let mut concat = String::new();
        for (img, meta) in &self.frames {
            let file_name = format!("frame_{:05}.png", meta.index);
            img.save_png(temp_dir.join(&file_name))?;
            concat.push_str(&format!(
                "file '{file_name}'\nduration {:.3}\n",
                f64::from(meta.delay_ms) / 1000.0
            ));
        }
        if let Some((_, last)) = self.frames.last() {
            concat.push_str(&format!("file 'frame_{:05}.png'\n", last.index));
        }
        let list_path = temp_dir.join("concat.txt");
        std::fs::write(&list_path, concat)?;
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let status = Command::new("ffmpeg")
            .args(["-y", "-f", "concat", "-safe", "0", "-i"])
            .arg(&list_path)
            .args([
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(output)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(&temp_dir);
        match status {
            Ok(s) if s.success() => Ok(VideoArtifact {
                path: output.to_path_buf(),
                format: VideoFormat::Mp4OrApng,
                width: self.width,
                height: self.height,
                frame_count: self.frames.len(),
                total_duration_ms,
            }),
            _ => Err(AutomationError::io("ffmpeg encoding failed")),
        }
    }
}

fn fit_to_canvas(src: &ImageBuffer, target_w: u32, target_h: u32) -> ImageBuffer {
    let mut dst = ImageBuffer::solid(target_w, target_h, Rgba::BLACK);
    let copy_w = src.width.min(target_w);
    let copy_h = src.height.min(target_h);
    let off_x = (target_w.saturating_sub(copy_w)) / 2;
    let off_y = (target_h.saturating_sub(copy_h)) / 2;
    for row in 0..copy_h {
        let src_start = ((row * src.width) * 4) as usize;
        let dst_start = (((off_y + row) * target_w + off_x) * 4) as usize;
        let len = (copy_w as usize) * 4;
        dst.pixels[dst_start..dst_start + len].copy_from_slice(&src.pixels[src_start..src_start + len]);
    }
    dst
}
