/-!
  # FerroUI.Spelling: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUISpelling.PublicItems

/-- `affix.rs`: its 19 public items have different names. -/
theorem affix_public_items : ([
    "Side", "Conditions", "Conditions::add", "Rule", "Group", "Group::len", "NewRule", "Affixes",
    "Affixes::new", "Affixes::matches", "Affixes::without", "Affixes::strip", "Affixes::is_zero",
    "Affixes::rules", "Affixes::class", "Affixes::apply", "Affixes::shrink", "Conditions::finish", "Matches"] : List String).Nodup := by
  decide

/-- `affix_file.rs`: its 13 public items have different names. -/
theorem affix_file_public_items : ([
    "Replacement", "Replacement::new", "Replacement::apply", "Break", "CompoundPattern", "Repeat",
    "CompoundOptions", "SuggestionOptions", "AffixFile", "parse_flags", "split_flags", "without",
    "AffixFile::read"] : List String).Nodup := by
  decide

/-- `casing.rs`: its 7 public items have different names. -/
theorem casing_public_items : ([
    "Case", "case_of", "Casing", "Casing::of_language", "Casing::small", "Casing::capitals", "Casing::initial"] : List String).Nodup := by
  decide

/-- `checker.rs`: its 11 public items have different names. -/
theorem checker_public_items : ([
    "DictionaryChecker", "DictionaryChecker::new", "DictionaryChecker::register",
    "DictionaryChecker::with_folder", "DictionaryChecker::with_system_folders",
    "DictionaryChecker::with_dictionary", "DictionaryChecker::with_user_dictionary",
    "DictionaryChecker::with_default_language", "DictionaryChecker::with_word_options",
    "DictionaryChecker::add_dictionary", "DictionaryChecker::dictionary"] : List String).Nodup := by
  decide

/-- `compound.rs`: its 2 public items have different names. -/
theorem compound_public_items : ([
    "Dictionary::has_compounds", "Dictionary::is_compound"] : List String).Nodup := by
  decide

/-- `conversion.rs`: its 3 public items have different names. -/
theorem conversion_public_items : ([
    "Conversions", "Conversions::add", "Conversions::convert"] : List String).Nodup := by
  decide

/-- `dictionary.rs`: its 15 public items have different names. -/
theorem dictionary_public_items : ([
    "DictionaryError", "Dictionary", "Form", "Verdict", "Dictionary::from_bytes", "Dictionary::load",
    "Dictionary::language", "Dictionary::word_characters", "Dictionary::word_count", "Dictionary::check",
    "Dictionary::check_with", "Dictionary::prepare", "Dictionary::is_right", "Dictionary::verdict",
    "Dictionary::simple"] : List String).Nodup := by
  decide

/-- `encoding.rs`: its 5 public items have different names. -/
theorem encoding_public_items : ([
    "Charset", "Charset::from_name", "Charset::default_of_format", "Charset::decode", "raw_bytes"] : List String).Nodup := by
  decide

/-- `flags.rs`: its 16 public items have different names. -/
theorem flags_public_items : ([
    "Flag", "FlagKind", "FlagKind::parse", "FlagKind::parse_one", "Traits", "Traits::any", "Traits::with",
    "SetId", "FlagSets", "FlagSets::add", "FlagSets::add_special", "FlagSets::finish_special",
    "FlagSets::finish", "FlagSets::traits", "FlagSets::flags", "FlagSets::contains"] : List String).Nodup := by
  decide

/-- `folders.rs`: its 4 public items have different names. -/
theorem folders_public_items : ([
    "Files", "system_folders", "find_dictionaries", "find_language"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 15 items have different names. -/
theorem lib_items : ([
    "affix", "affix_file", "casing", "checker", "compound", "conversion", "dictionary", "encoding", "flags",
    "folders", "lookup", "similar", "stems", "suggest", "words"] : List String).Nodup := by
  decide

/-- `lookup.rs`: its 17 public items have different names. -/
theorem lookup_public_items : ([
    "Work", "Work::new", "Work::restart", "Work::restart_suggestion", "Work::step", "Work::table", "Analysis",
    "Analysis::sets", "Analysis::has", "Analysis::traits", "Analysis::is_complete", "Analysis::may_be_inside",
    "Visit", "Dictionary::visit_affixed", "Dictionary::entries", "Dictionary::flags_of", "Dictionary::analysis"] : List String).Nodup := by
  decide

/-- `stems.rs`: its 10 public items have different names. -/
theorem stems_public_items : ([
    "Stems", "Stems::new", "Stems::add", "Stems::word", "Stems::value", "Stems::find", "Stems::len",
    "Stems::shrink", "Entries", "Entries::is_empty"] : List String).Nodup := by
  decide

/-- `suggest.rs`: its 3 public items have different names. -/
theorem suggest_public_items : ([
    "SuggestOptions", "Dictionary::suggest", "Dictionary::suggest_with"] : List String).Nodup := by
  decide

/-- `words.rs`: its 6 public items have different names. -/
theorem words_public_items : ([
    "WordOptions", "WordOptions::with_skip_capitals", "words", "words_with", "Words", "ascii"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUISpelling.PublicItems
