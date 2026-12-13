import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6aPlatformOsPart2 : List LawEntry := [
  { theoremName := "FerroLean.IOS.Clipboard.ios_clipboard_uti_roundtrip_and_app_prefix_exclusion"
    subsystem   := "iOS Clipboard UTI"
    sourceFile  := "src/iOS/FerroUI.iOS/clipboard/clipboard_data_format_helper.rs"
    sourceLines := "L7-L52"
    summary     := "iOS pasteboard UTI mapping round-trips Text/File/Bitmap, collapses all 4 image UTIs to Bitmap, and rejects app-prefixed UTIs as text." },
  { theoremName := "FerroLean.IOS.Eagl.ios_eagl_vertical_flip_and_bgra_swizzle_involutions"
    subsystem   := "iOS EAGL Layer FBO"
    sourceFile  := "src/iOS/FerroUI.iOS/eagl/layer_fbo.rs"
    sourceLines := "L139-L172"
    summary     := "EAGL capture row reflection y -> h-1-y and RGBA<->BGRA swizzle (r,g,b,a)->(b,g,r,a) are exact involutions preserving (g,a)." },
  { theoremName := "FerroLean.IOS.Storage.ios_storage_combine_identities_and_rooted_override"
    subsystem   := "iOS Storage Path Combine"
    sourceFile  := "src/iOS/FerroUI.iOS/storage/ios_storage_item.rs"
    sourceLines := "L10-L22"
    summary     := "iOS POSIX path combine satisfies empty left/right identities, rooted-name override, and avoids double slashes." }
]

end FerroLean.Registry
