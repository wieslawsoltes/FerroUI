/-!
  # FerroUI.OpenXml.Encryption: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.PublicItems

/-- `agile.rs`: its 3 items for its own crate have different names. -/
theorem agile_public_items : ([
    "split_package", "decrypt", "encrypt"] : List String).Nodup := by
  decide

/-- `cipher.rs`: its 11 items for its own crate have different names. -/
theorem cipher_public_items : ([
    "Cipher", "Cipher::new", "Cipher::encrypt_single", "Cipher::decrypt_single", "Cipher::encrypt_chain",
    "Cipher::decrypt_chain", "hash", "keyed_hash", "password_hash", "sized", "start_of"] : List String).Nodup := by
  decide

/-- `compound.rs`: its 10 public items have different names. -/
theorem compound_public_items : ([
    "CompoundFile", "CompoundFile::is_compound", "CompoundFile::open", "CompoundFile::streams",
    "CompoundFile::has", "CompoundFile::stream", "CompoundWriter", "CompoundWriter::new",
    "CompoundWriter::add", "CompoundWriter::finish"] : List String).Nodup := by
  decide

/-- `data_spaces.rs`: it has one item for its own crate. -/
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

/-- `standard.rs`: its 2 items for its own crate have different names. -/
theorem standard_public_items : ([
    "decrypt", "encrypt"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.PublicItems
