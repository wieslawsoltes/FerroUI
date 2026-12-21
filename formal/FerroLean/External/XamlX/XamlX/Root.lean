/-!
  # FerroLean.External.XamlX.XamlX.Root
-/

namespace FerroLean.External.XamlX.XamlX.Root

inductive XamlErrKind | xml | parse | transform | load | typeSys | ast | other
  deriving DecidableEq, Repr

def isXmlErr : XamlErrKind → Bool
  | .xml | .parse | .transform | .load => true
  | _ => false

def isTypeSysErr : XamlErrKind → Bool
  | .typeSys => true
  | _ => false

theorem xaml_error_hierarchy_disjoint_xml_vs_type_system (k : XamlErrKind) :
    (k = .parse → isXmlErr k = true) ∧
    ¬ (isXmlErr k = true ∧ isTypeSysErr k = true) := by
  cases k <;> decide

end FerroLean.External.XamlX.XamlX.Root
