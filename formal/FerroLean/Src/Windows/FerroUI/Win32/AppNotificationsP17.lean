/-!
  # src/Windows/FerroUI.Win32 :: `app_notification_manager.rs` (#1866)

  The toast notifications of Windows: the tag Windows keeps a notification by (`toast_tag`), the
  notifications shown in this run (`record_shown`: one per id and one per tag and group), the
  calls of the toast history for a removal (`history_removals`) and what remains after it
  (`retain_after_removal`), the setting of `IToastNotifier.Setting`, and whether COM started the
  process for its activator (`launched_by_com`).
-/

namespace FerroLean.Src.Windows.FerroUI.Win32.AppNotificationsP17

/-- A notification shown in this run. -/
structure Entry where
  id : Nat
  tag : String
  group : String
  deriving DecidableEq, Repr

/-- `record_shown`: the entry replaces the one with its tag and group and the one with its id. -/
def recordShown (shown : List Entry) (e : Entry) : List Entry :=
  shown.filter (fun o => !(o.tag == e.tag && o.group == e.group) && o.id != e.id) ++ [e]

/-- `app_notification_manager.rs` (L117-L120): after a notification is shown, it is the last one
    recorded and no other recorded one has its id or its tag and group, so the records never hold
    two notifications Windows would keep as one; nothing is recorded twice for one show. -/
theorem win32_record_shown_replaces (shown : List Entry) (e : Entry) :
    (recordShown shown e).getLast? = some e ∧
    (∀ o ∈ shown.filter (fun o => !(o.tag == e.tag && o.group == e.group) && o.id != e.id),
      o.id ≠ e.id ∧ (o.tag ≠ e.tag ∨ o.group ≠ e.group)) ∧
    (recordShown shown e).length ≤ shown.length + 1 := by
  refine ⟨by simp [recordShown], ?_, ?_⟩
  · intro o ho
    have h := (List.mem_filter.mp ho).2
    simp only [Bool.and_eq_true, Bool.not_eq_true', bne_iff_ne, ne_eq] at h
    refine ⟨h.2, ?_⟩
    by_cases ht : o.tag = e.tag
    · right; intro hg; simp [ht, hg] at h
    · exact Or.inl ht
  · simp [recordShown]
    exact List.length_filter_le _ _

/-- What the application asks to remove. -/
inductive Removal
  | id (n : Nat)
  | tag (t : String)
  | tagAndGroup (t g : String)
  | group (g : String)
  | all
  deriving DecidableEq, Repr

/-- Whether a removal removes a recorded notification. -/
def removes (r : Removal) (e : Entry) : Bool :=
  match r with
  | .id n => e.id == n
  | .tag t => e.tag == t
  | .tagAndGroup t g => e.tag == t && e.group == g
  | .group g => e.group == g
  | .all => true

/-- `retain_after_removal`. -/
def retainAfter (r : Removal) (shown : List Entry) : List Entry :=
  match r with
  | .id n => shown.filter (fun e => e.id != n)
  | .tag t => shown.filter (fun e => e.tag != t)
  | .tagAndGroup t g => shown.filter (fun e => e.tag != t || e.group != g)
  | .group g => shown.filter (fun e => e.group != g)
  | .all => []

/-- `app_notification_manager.rs` (L145-L154): after a removal no recorded notification is one it
    removes, and every recorded notification it does not remove stays. -/
theorem win32_retain_after_removal (r : Removal) (shown : List Entry) :
    retainAfter r shown = shown.filter (fun e => !removes r e) := by
  cases r with
  | all => simp [retainAfter, removes]
  | id n => rfl
  | tag t => rfl
  | tagAndGroup t g =>
    simp only [retainAfter, removes]
    congr 1; funext e
    show (!(e.tag == t) || !(e.group == g)) = !((e.tag == t) && (e.group == g))
    cases e.tag == t <;> cases e.group == g <;> rfl
  | group g => rfl

/-- A call of the toast history. -/
inductive HistoryRemoval
  | groupedTag (tag group : String)
  | group (g : String)
  | all
  deriving DecidableEq, Repr

/-- The groups a tag was shown in this run, without a group first, each once. -/
def tagGroups (t : String) (shown : List Entry) : List String :=
  shown.foldl (fun gs e => if e.tag == t && !gs.contains e.group then gs ++ [e.group] else gs) [""]

/-- `history_removals`. -/
def historyRemovals (r : Removal) (shown : List Entry) : List HistoryRemoval :=
  match r with
  | .id n => (shown.filter (fun e => e.id == n)).map (fun e => .groupedTag e.tag e.group)
  | .tag t => (tagGroups t shown).map (fun g => .groupedTag t g)
  | .tagAndGroup t g => [.groupedTag t g]
  | .group g => [.group g]
  | .all => [.all]

/-- `app_notification_manager.rs` (L125-L143): an id not shown in this run removes nothing; a tag
    is removed without a group and in each group it was shown in, once each; the other removals
    are one call of the history. -/
theorem win32_history_removals (n : Nat) (t g : String) :
    historyRemovals (.id n) [] = [] ∧
    historyRemovals (.tag "t") [⟨1, "t", "a"⟩, ⟨2, "t", "a"⟩, ⟨3, "u", "b"⟩, ⟨4, "t", ""⟩] =
      [.groupedTag "t" "", .groupedTag "t" "a"] ∧
    historyRemovals (.id 2) [⟨1, "t", "a"⟩, ⟨2, "u", "b"⟩] = [.groupedTag "u" "b"] ∧
    historyRemovals (.tagAndGroup t g) [] = [.groupedTag t g] ∧
    historyRemovals .all [] = [.all] := by
  refine ⟨rfl, by decide, by decide, rfl, rfl⟩

inductive Setting
  | enabled | disabledForApplication | disabledForUser | disabledByGroupPolicy | disabledByManifest
  deriving DecidableEq, Repr

/-- `notification_setting_from` (`NotificationSetting`). -/
def settingFrom (v : Int) : Setting :=
  if v = 0 then .enabled else if v = 2 then .disabledForUser
  else if v = 3 then .disabledByGroupPolicy else if v = 4 then .disabledByManifest
  else .disabledForApplication

/-- `toast_tag`: the tag of the notification, or one of its id. -/
def toastTag (id : Nat) (tag : String) : String := if tag.isEmpty then "ferroui." ++ toString id else tag

def lower (s : List Char) : List Char := s.map Char.toLower

/-- `launched_by_com`: an argument after the executable is `-Embedding`, `/Embedding` or
    `-ToastActivated`, in any case. -/
def launchedByCom (args : List (List Char)) : Bool :=
  (args.drop 1).any (fun a =>
    [lower "-Embedding".toList, lower "/Embedding".toList, lower "-ToastActivated".toList].contains (lower a))

/-- `app_notification_manager.rs` (L107-L114, L156-L174): Windows' 0 is enabled, 2 to 4 the user,
    a group policy and the manifest, and 1 or any other value disabled for the application; a
    notification without a tag is kept by a tag of its id; COM started the process when an argument
    after the executable is one of its three switches in any case, never by the executable name. -/
theorem win32_setting_tag_and_launch :
    settingFrom 0 = .enabled ∧ settingFrom 1 = .disabledForApplication ∧
    settingFrom 2 = .disabledForUser ∧ settingFrom 3 = .disabledByGroupPolicy ∧
    settingFrom 4 = .disabledByManifest ∧ settingFrom 9 = .disabledForApplication ∧
    toastTag 7 "" = "ferroui.7" ∧ toastTag 7 "news" = "news" ∧
    launchedByCom ["app.exe".toList, "-embedding".toList] = true ∧
    launchedByCom ["app.exe".toList, "-TOASTACTIVATED".toList] = true ∧
    launchedByCom ["-Embedding".toList] = false ∧
    launchedByCom ["app.exe".toList, "--Embedding".toList] = false := by
  decide

end FerroLean.Src.Windows.FerroUI.Win32.AppNotificationsP17
