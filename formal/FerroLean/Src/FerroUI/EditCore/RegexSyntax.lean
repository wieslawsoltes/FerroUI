/-!
  # FerroLean.Src.FerroUI.EditCore.RegexSyntax
-/

namespace FerroLean.EditCore.RegexSyntax

def surrogateBlocks : List (Nat × Nat) := [(0xD800, 0xDB7F), (0xDB80, 0xDBFF), (0xDC00, 0xDFFF)]

theorem unicode_surrogate_blocks_exact_partition_bmp :
    surrogateBlocks.all (fun r => r.1 ≤ r.2 && r.1 % 16 == 0 && (r.2 + 1) % 16 == 0) = true ∧
    0xDB7F + 1 = 0xDB80 ∧ 0xDBFF + 1 = 0xDC00 := by
  decide

end FerroLean.EditCore.RegexSyntax
