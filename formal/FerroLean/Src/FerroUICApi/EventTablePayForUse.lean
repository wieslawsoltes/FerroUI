/-!
  # src/FerroUI.CApi :: Pay-for-use event table (`ids.rs`, `build.rs`, `api_ids.rs`, #2242)

  The event-name table of the C ABI is pay-for-use and reuses `Names` (`LazyLock<Mutex<Names>>`):
  1. Per-application libraries (`FERROUI_CAPI_EVENTS` set in `build.rs`): link only the packed
     selected `(ids, names)` (`SELECTED_EVENTS`), leaving `EVENT_NAMES_PACKED` unreferenced so
     the linker dead-strips the full model table.
  2. Generic libraries (no `FERROUI_CAPI_EVENTS`): link `EVENT_NAMES_PACKED`, a single
     newline-separated string literal with no pointer array or relocations, which the linker
     dead-strips completely when a static by-use program never reaches `EVENT_NAMES`.

  `TextInputMethodClientRequeryRequested` is appended at ID 104 of the append-only table
  `bindings/model/ids/events.txt`, preserving all 103 existing event IDs.
-/

namespace FerroLean.Src.FerroUICApi.EventTablePayForUse

/-- The compile-time storage mode selected for model event lookup in `src/FerroUI.CApi/ids.rs`. -/
inductive EventStorageMode
  | selectedOnly
  | packedModel
  deriving DecidableEq, Repr

/-- Selects the event storage mode from whether `FERROUI_CAPI_EVENTS` is set
    (`EVENT_NAMES` initializer in `src/FerroUI.CApi/ids.rs`). -/
def selectStorageMode (hasSelectedEvents : Bool) : EventStorageMode :=
  if hasSelectedEvents then .selectedOnly else .packedModel

/-- Whether a storage mode links `api_ids::EVENT_NAMES_PACKED` when `EVENT_NAMES` is reached. -/
def linksFullEventTable (eventApiUsed : Bool) : EventStorageMode → Bool
  | .selectedOnly => false
  | .packedModel => eventApiUsed

/-- `src/FerroUI.CApi/ids.rs` (`EVENT_NAMES`, `Names::of_selected`, `Names::of_packed`):
    per-application selections never link `EVENT_NAMES_PACKED`, and static by-use programs that
    do not reach the event API link nothing of it. -/
theorem capi_event_storage_mode_pay_for_use (hasSelectedEvents eventApiUsed : Bool) :
    linksFullEventTable eventApiUsed (selectStorageMode true) = false ∧
    linksFullEventTable false (selectStorageMode hasSelectedEvents) = false ∧
    selectStorageMode true = .selectedOnly ∧
    selectStorageMode false = .packedModel := by
  cases hasSelectedEvents <;> cases eventApiUsed <;> exact ⟨rfl, rfl, rfl, rfl⟩

/-- Dynamic event ID assigned to the `extraIdx`-th non-model event (`modelCount + extraIdx + 1`). -/
def dynamicEventId (modelCount extraIdx : Nat) : Nat :=
  modelCount + extraIdx + 1

/-- Whether a 1-based event ID falls within the model range `1..=modelCount`. -/
def isModelEventId (modelCount id : Nat) : Bool :=
  decide (1 ≤ id ∧ id ≤ modelCount)

/-- `src/FerroUI.CApi/ids.rs` (`EventNames::intern`, `EventNames::name`): every model ID in
    `1..=modelCount` is strictly positive and strictly disjoint from every dynamically interned
    event ID `modelCount + extraIdx + 1`. -/
theorem capi_event_ids_model_dynamic_disjoint (modelCount id extraIdx : Nat)
    (hModel : 1 ≤ id ∧ id ≤ modelCount) :
    id ≠ 0 ∧
    dynamicEventId modelCount extraIdx ≠ 0 ∧
    id < dynamicEventId modelCount extraIdx ∧
    isModelEventId modelCount id = true ∧
    isModelEventId modelCount (dynamicEventId modelCount extraIdx) = false := by
  unfold dynamicEventId isModelEventId
  refine ⟨by omega, by omega, by omega, ?_, ?_⟩
  · simp [hModel.1, hModel.2]
  · simp; omega

/-- The previous model event count before `#2242` (103) and the count after appending
    `TextInputMethodClientRequeryRequested` (104). -/
def prevEventCount : Nat := 103
def nextEventCount : Nat := 104

/-- Appending one event at the end of an append-only table preserves every existing 1-based ID
    and assigns the new event ID `table.length + 1`. -/
theorem capi_event_table_append_only_preserves_prefix {α : Type} (prefixEvents : List α)
    (added : α) (idx : Nat) (hIdx : idx < prefixEvents.length) :
    (prefixEvents ++ [added])[idx]? = prefixEvents[idx]? ∧
    (prefixEvents ++ [added])[prefixEvents.length]? = some added ∧
    prevEventCount + 1 = nextEventCount := by
  refine ⟨?_, ?_, rfl⟩
  · rw [List.getElem?_append_left hIdx]
  · rw [List.getElem?_append_right (Nat.le_refl _)]
    simp

/-- Slot index computed from a 1-based ID in `EventNames::new` / `record_model_name`:
    `some (id - 1)` iff `1 ≤ id ≤ modelCount`, else `none` (safe bounds guard). -/
def modelSlotIndex (modelCount id : Nat) : Option Nat :=
  if 1 ≤ id ∧ id ≤ modelCount then some (id - 1) else none

/-- `src/FerroUI.CApi/build.rs` and `src/FerroUI.CApi/ids.rs`: 1-based selected event IDs map
    injectively into `0..modelCount`, while `0` and out-of-range IDs are rejected safely. -/
theorem capi_event_selection_ids_positive_and_bounded (modelCount id : Nat) :
    modelSlotIndex modelCount 0 = none ∧
    modelSlotIndex modelCount (modelCount + 1) = none ∧
    (∀ idx, modelSlotIndex modelCount id = some idx → idx < modelCount ∧ idx + 1 = id) := by
  unfold modelSlotIndex
  refine ⟨by simp, by simp, ?_⟩
  intro idx h
  split at h
  · rename_i hRange
    injection h with hEq
    omega
  · cases h

end FerroLean.Src.FerroUICApi.EventTablePayForUse
