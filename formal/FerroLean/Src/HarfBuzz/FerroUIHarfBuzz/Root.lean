/-!
  # FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root
-/

namespace FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root

/-- `PlainAsciiTable` fast-path eligibility (`HarfBuzz`, `ProGPU`, `ProGPU.Rust`):
    MUST reject fonts containing AAT `trak` OR `kerx` (in addition to `GSUB`/`GPOS`/`morx`/`mort`)
    so macOS system fonts (e.g. SFNS) never bypass optical tracking or AAT kerning! -/
def plainAsciiFastPathAllowed (hasGsub hasGpos hasMorx hasMort hasTrak hasKerx : Bool) : Bool :=
  !hasGsub && !hasGpos && !hasMorx && !hasMort && !hasTrak && !hasKerx

theorem plain_ascii_rejects_kerx_and_trak (g1 g2 m1 m2 : Bool) :
    plainAsciiFastPathAllowed g1 g2 m1 m2 true false = false ∧
    plainAsciiFastPathAllowed g1 g2 m1 m2 false true = false := by
  unfold plainAsciiFastPathAllowed
  simp

end FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root
