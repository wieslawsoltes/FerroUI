/-!
  # FerroLean.Src.FerroUIFontsWeb.Root
-/

namespace FerroLean.Src.FerroUIFontsWeb.Root

-- 11. src/FerroUI.Fonts.Web (`font_data_stream.rs:L12-44`)
def streamReadStep (pos total bufLen : Nat) : Nat × Nat :=
  let count := min (total - pos) bufLen
  (pos + count, count)

theorem fonts_web_stream_read_bounds_and_conservation (pos total bufLen : Nat) (h : pos ≤ total) :
    let (pos', cnt) := streamReadStep pos total bufLen
    pos ≤ pos' ∧ pos' ≤ total ∧ cnt = pos' - pos ∧ cnt ≤ bufLen := by
  unfold streamReadStep; dsimp only; omega

end FerroLean.Src.FerroUIFontsWeb.Root
