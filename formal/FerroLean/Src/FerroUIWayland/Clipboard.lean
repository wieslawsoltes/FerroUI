/-!
  # FerroLean.Src.FerroUIWayland.Clipboard
-/

namespace FerroLean.Src.FerroUIWayland.Clipboard

inductive WlDataFmt | text | file | bitmap deriving DecidableEq

def toPrefMime : WlDataFmt → String
  | .text => "text/plain;charset=utf-8"
  | .file => "text/uri-list"
  | .bitmap => "image/png"

def fromMime (s : String) : Option WlDataFmt :=
  if s = "text/plain;charset=utf-8" ∨ s = "text/plain" then some .text
  else if s = "text/uri-list" then some .file
  else if s = "image/png" then some .bitmap
  else none

theorem wayland_mime_roundtrip_and_preferred_head (f : WlDataFmt) :
    fromMime (toPrefMime f) = some f ∧
    fromMime "text/plain" = some .text := by
  cases f <;> decide

end FerroLean.Src.FerroUIWayland.Clipboard
