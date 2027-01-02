/-!
  # FerroUI.OpenXml.Encryption: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.PublicItems

/-- `data_spaces.rs`: its 1 public item has a name. -/
theorem data_spaces_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `embedded.rs`: its 6 public items have different names. -/
theorem embedded_public_items : ([
    "EmbeddedFile", "EmbeddedPart", "EmbeddedFile::new", "EmbeddedFile::of_part", "EmbeddedFile::extension",
    "EmbeddedFile::part"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 7 public items have different names. -/
theorem lib_public_items : ([
    "EncryptionError", "Result", "Protection", "is_encrypted", "decrypt", "encrypt", "encrypt_with"] : List String).Nodup := by
  decide

/-- `standard.rs`: its 2 public items have different names. -/
theorem standard_public_items : ([
    "decrypt", "encrypt"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.PublicItems
