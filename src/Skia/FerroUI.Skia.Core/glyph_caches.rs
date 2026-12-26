//! A glyph cache of Skia for each thread, where several threads draw text at the same time.
//!
//! Skia keeps the glyphs it rasterized, and their metrics, in one cache for the whole process
//! (`SkStrikeCache`). A lock guards it, and a text that is drawn for the first time takes that lock twice: for the
//! positions of its glyphs and for their pictures. It is held for a moment only, but a thread that finds it
//! taken sleeps in the kernel. The threads that draw the bands of one frame ask at the same time, thousands of
//! times in a frame, and spent as long asleep as they worked (docs/porting/desktop-performance.md, section 9.154).
//!
//! Skia has a switch for this: with it every thread has a cache of its own, whose lock no other thread takes.
//! The glyphs are the same ones. What it costs is that each thread rasterizes a glyph it draws, and that Skia
//! never frees the cache of a thread that ended. The threads that draw text through this crate free it here.

use std::sync::atomic::{AtomicBool, Ordering};

unsafe extern "C" {
    /// The switch of Skia (`SkStrikeCache.cpp`): read each time a cache is asked for.
    #[cfg_attr(
        target_env = "msvc",
        link_name = "\u{1}?gSkUseThreadLocalStrikeCaches_IAcknowledgeThisIsIncrediblyExperimental@@3_NA"
    )]
    static mut gSkUseThreadLocalStrikeCaches_IAcknowledgeThisIsIncrediblyExperimental: bool;
}

fn by_thread() -> &'static AtomicBool {
    // SAFETY: a `bool` of the program, valid and aligned for as long as it runs; this crate writes it as an
    // atomic only, and Skia only reads it.
    unsafe { AtomicBool::from_ptr(&raw mut gSkUseThreadLocalStrikeCaches_IAcknowledgeThisIsIncrediblyExperimental) }
}

/// From now on every thread has a glyph cache of its own. For the first threads that draw text beside the
/// render thread; it stays so for the process.
pub fn keep_glyphs_by_thread() {
    if by_thread().load(Ordering::Relaxed) {
        return;
    }
    // Nothing is looked up any more in the cache the threads shared: what no text holds goes.
    skia_safe::graphics::purge_font_cache();
    by_thread().store(true, Ordering::Relaxed);
}

/// This thread draws text: when it has a glyph cache of its own, the glyphs go with the thread.
#[inline]
pub fn thread_draws_text() {
    if by_thread().load(Ordering::Relaxed) {
        // A thread that is ending draws nothing more that has to go.
        let _ = ENDS.try_with(|_| ());
    }
}

/// Frees the glyphs of this thread that no text holds, when it has a cache of its own.
pub fn trim_glyphs_of_thread() {
    if by_thread().load(Ordering::Relaxed) {
        skia_safe::graphics::purge_font_cache();
    }
}

#[derive(Default)]
struct EndOfThread {
    /// How many fonts of a size the cache of the thread still has at the end.
    #[cfg(test)]
    left: std::cell::RefCell<Option<std::sync::mpsc::Sender<i32>>>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static ENDS: EndOfThread = EndOfThread::default();
}

impl Drop for EndOfThread {
    fn drop(&mut self) {
        skia_safe::graphics::purge_font_cache();
        #[cfg(test)]
        if let Some(left) = self.left.take() {
            let _ = left.send(skia_safe::graphics::font_cache_count_used());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{graphics, surfaces, Color, Data, Font, FontMgr, Paint};

    /// The picture of a text drawn on this thread, as a run of this crate draws it.
    fn drawn_text() -> Vec<u8> {
        let inter = Data::new_copy(include_bytes!("../FerroUI.Skia/test_assets/assets/Inter-Regular.ttf"));
        let face = FontMgr::new().new_from_data(inter, None).expect("the font loads");
        let mut surface = surfaces::raster_n32_premul((160, 40)).expect("a surface in memory");
        surface.canvas().clear(Color::WHITE);
        thread_draws_text();
        surface.canvas().draw_str("0123456789", (4.0, 28.0), &Font::new(face, 21.0), &Paint::default());
        surface.peek_pixels().expect("its pixels").bytes().expect("in rows").to_vec()
    }

    #[test]
    fn each_thread_has_its_glyphs_and_takes_them_along() {
        let shared = drawn_text();
        keep_glyphs_by_thread();

        let (sender, left) = std::sync::mpsc::channel();
        let (picture, own, others) = std::thread::spawn(move || {
            let picture = drawn_text();
            ENDS.with(|ends| ends.left.replace(Some(sender)));
            // A thread that drew nothing has no glyphs, whatever the others drew.
            let others = std::thread::spawn(graphics::font_cache_count_used).join().expect("the thread ends");
            (picture, graphics::font_cache_count_used(), others)
        })
        .join()
        .expect("the thread ends");

        assert!(own > 0, "the glyphs are in the cache of the thread that drew them");
        assert_eq!(others, 0);
        assert!(shared == picture, "they are the same glyphs");
        assert_eq!(left.recv(), Ok(0), "nothing is left of a thread that ended");
    }
}
