import FerroLean.Core.LawEntry

namespace FerroLean.Registry.Catalogs
open FerroLean.Core.LawEntry

def laws : List LawEntry := [
  LawEntry.mk "FerroLean.Catalogs.CodebaseCatalog.ferroui_codebase_catalog_all_valid" "Codebase/Catalog" "formal/FerroLean/Catalogs/CodebaseCatalog.lean" "L1-L450" "Every FerroUI crate has non-empty path, positive live file count, and kernel-audited primary law.",
  LawEntry.mk "FerroLean.Catalogs.CodebaseCatalog.ferroui_codebase_catalog_count" "Codebase/Catalog" "formal/FerroLean/Catalogs/CodebaseCatalog.lean" "L1-L460" "100.0% FerroUI codebase catalog enumerates all 184 crates/projects across 10 domains.",
  LawEntry.mk "FerroLean.Catalogs.CodebaseCatalog.ferroui_codebase_catalog_covers_all_domains" "Codebase/Catalog" "formal/FerroLean/Catalogs/CodebaseCatalog.lean" "L1-L450" "Every one of FerroUI's 10 architectural domains is covered by the machine-checked codebase catalog.",
  LawEntry.mk "FerroLean.Catalogs.CodebaseCatalog.ferroui_codebase_catalog_unique_paths" "Codebase/Catalog" "formal/FerroLean/Catalogs/CodebaseCatalog.lean" "L1-L460" "All 184 FerroUI codebase catalog entries have strictly unique paths (O(N) chunked sorted proof).",
  LawEntry.mk "FerroLean.Catalogs.ShaderCatalog.ferroui_shader_catalog_count" "Shaders" "formal/FerroLean/Catalogs/ShaderCatalog.lean" "L225-L275" "100% FerroUI shader catalog covers all 25 shader sources (5 standalone files + 20 inline modules).",
  LawEntry.mk "FerroLean.Catalogs.ShaderCatalog.ferroui_shader_catalog_unique_and_mapped" "Shaders" "formal/FerroLean/Catalogs/ShaderCatalog.lean" "L225-L275" "All 25 FerroUI shader catalog paths are unique and mapped to kernel-audited Lean theorems.",
  LawEntry.mk "FerroLean.Catalogs.TextStackCatalog.ferroui_text_catalog_all_valid" "Text/Catalog" "formal/FerroLean/Catalogs/TextStackCatalog.lean" "L1-L220" "Every FerroUI text-stack unit has non-empty path, positive live file count, and audited primary law.",
  LawEntry.mk "FerroLean.Catalogs.TextStackCatalog.ferroui_text_catalog_count" "Text/Catalog" "formal/FerroLean/Catalogs/TextStackCatalog.lean" "L1-L220" "100% FerroUI text-stack catalog enumerates all 48 implementation units across all 19 implementations (884 files).",
  LawEntry.mk "FerroLean.Catalogs.TextStackCatalog.ferroui_text_catalog_covers_all_implementations" "Text/Catalog" "formal/FerroLean/Catalogs/TextStackCatalog.lean" "L1-L220" "Every one of FerroUI's 19 text implementations is covered by the machine-checked text-stack catalog.",
  LawEntry.mk "FerroLean.Catalogs.TextStackCatalog.ferroui_text_catalog_unique_paths" "Text/Catalog" "formal/FerroLean/Catalogs/TextStackCatalog.lean" "L1-L220" "All 48 FerroUI text-stack catalog entries have strictly unique paths (O(N) sorted proof)."
]

end FerroLean.Registry.Catalogs
