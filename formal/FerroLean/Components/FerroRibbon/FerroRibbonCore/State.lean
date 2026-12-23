/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.State
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.State

structure EntryMap where
  live : Nat
  vacant : Nat
  cap : Nat

def EntryMap.insNew (m : EntryMap) : EntryMap :=
  if 0 < m.vacant then ⟨m.live + 1, m.vacant - 1, m.cap⟩ else ⟨m.live + 1, 0, m.cap + 1⟩

def EntryMap.rem (m : EntryMap) : EntryMap :=
  if 0 < m.live then ⟨m.live - 1, m.vacant + 1, m.cap⟩ else m

theorem ribbon_state_entries_vacant_slot_conservation (m : EntryMap) (h : m.live + m.vacant = m.cap) :
    m.insNew.live + m.insNew.vacant = m.insNew.cap ∧
    m.rem.live + m.rem.vacant = m.rem.cap := by
  unfold EntryMap.insNew EntryMap.rem
  constructor
  · by_cases hv : 0 < m.vacant <;> simp [hv] <;> omega
  · by_cases hl : 0 < m.live <;> simp [hl] <;> omega

end FerroLean.Components.FerroRibbon.FerroRibbonCore.State
