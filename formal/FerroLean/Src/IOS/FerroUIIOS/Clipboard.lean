/-!
  # FerroLean.Src.IOS.FerroUIIOS.Clipboard
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Clipboard

inductive IosClipFmt | text | file | bitmap deriving DecidableEq

def toSysUti : IosClipFmt → String
  | .text => "public.utf8-plain-text"
  | .file => "public.file-url"
  | .bitmap => "public.png"

def fromSysUti (u : String) : IosClipFmt :=
  if u = "public.utf8-plain-text" then .text
  else if u = "public.file-url" then .file
  else .bitmap

def isTextUti (hasAppPrefix rawText : Bool) : Bool := !hasAppPrefix && rawText

theorem ios_clipboard_uti_roundtrip_and_app_prefix_exclusion (f : IosClipFmt) (raw : Bool) :
    fromSysUti (toSysUti f) = f ∧
    isTextUti true raw = false ∧
    (["public.image", "public.png", "public.jpeg", "public.tiff"].all fun u => fromSysUti u == .bitmap) = true := by
  cases f <;> cases raw <;> decide

end FerroLean.Src.IOS.FerroUIIOS.Clipboard
