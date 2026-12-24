/-!
  # FerroLean.Src.FerroUITextMate.Root
-/

namespace FerroLean.Src.FerroUITextMate.Root

-- 12. src/FerroUI.TextMate (`metadata.rs:L16-57`)
def tmPackAttrs (lang tok bal style fg bg : Nat) : Nat :=
  (lang % 256) +
  ((tok % 4) * 256) +
  ((bal % 2) * 1024) +
  ((style % 16) * 2048) +
  ((fg % 512) * 32768) +
  ((bg % 256) * 16777216)

theorem textmate_encoded_attrs_pack_unpack_bijection (lang tok bal style fg bg : Nat)
    (hl : lang < 256) (ht : tok < 4) (hb : bal < 2) (hs : style < 16) (hf : fg < 512) (hbg : bg < 256) :
    let p := tmPackAttrs lang tok bal style fg bg
    p % 256 = lang ∧
    (p / 256) % 4 = tok ∧
    (p / 1024) % 2 = bal ∧
    (p / 2048) % 16 = style ∧
    (p / 32768) % 512 = fg ∧
    (p / 16777216) % 256 = bg := by
  unfold tmPackAttrs
  dsimp only
  refine ⟨by omega, by omega, by omega, by omega, by omega, by omega⟩

end FerroLean.Src.FerroUITextMate.Root
