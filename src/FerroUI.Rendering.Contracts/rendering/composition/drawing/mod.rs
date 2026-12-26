//! Pure render-operation slab arena and recording block contracts.

#[doc(hidden)]
pub mod recording_block;
pub mod render_op_arena;

pub use render_op_arena::{
    current_thread_arena_stats, shrink_current_thread_arena_at_rest, RenderOpArena, RenderOpArenaStats, RenderSlice,
};
