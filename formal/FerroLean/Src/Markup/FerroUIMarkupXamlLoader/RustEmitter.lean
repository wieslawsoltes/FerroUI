/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter

theorem bytecode_image_append_only_preserves_prior_slices (off codeLen bytesLen extra : Nat)
    (hin : off + codeLen ≤ bytesLen) :
    off + codeLen ≤ bytesLen + extra := by
  omega

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter
