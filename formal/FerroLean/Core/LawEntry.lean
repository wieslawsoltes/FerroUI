/-!
  # FerroLean.Core.LawEntry

  Shared verified-law registry record.
-/

namespace FerroLean.Core.LawEntry

structure LawEntry where
  theoremName : String
  subsystem   : String
  sourceFile  : String
  sourceLines : String
  summary     : String
  deriving Repr, DecidableEq

end FerroLean.Core.LawEntry
