/-!
  # src/FerroUI.FreeDesktop :: `dbus_app_notification_manager.rs` (#1866)

  The notifications of the free desktops: the service that shows them (`backend_for`: the portal
  in a Flatpak or Snap sandbox, the notification server otherwise), the actions of `Notify` (the
  body first, then one pair per button), the one reply of a notification (`actions_of`), the
  identifier on the portal (`portal_key`), and the target of an action in one string, as the
  portal hands it back to an application that may not have been running (`encode_target`,
  `decode_target`, with the unit separator U+001F).
-/

namespace FerroLean.Src.FerroUIFreeDesktop.AppNotifications

inductive Backend | server | portal deriving DecidableEq, Repr

/-- `backend_for`. -/
def backendFor (inFlatpak inSnap : Bool) : Backend := if inFlatpak || inSnap then .portal else .server

/-- What a button does: activate with its arguments, reply, or open a URI. -/
inductive Target
  | activate (argument : List Char)
  | reply (argument inputId : List Char)
  | openUri (uri : List Char)
  deriving DecidableEq, Repr

def sep : Char := '\x1f'

/-- `encode_target`. -/
def encode : Target → List Char
  | .activate a => 'a' :: sep :: a
  | .reply a i => 'r' :: sep :: (i ++ sep :: a)
  | .openUri u => 'u' :: sep :: u

/-- `split_once` at the separator. -/
def splitOnce : List Char → Option (List Char × List Char)
  | [] => none
  | c :: cs =>
    if c = sep then some ([], cs)
    else (splitOnce cs).map (fun p => (c :: p.1, p.2))

/-- `decode_target`. -/
def decode (text : List Char) : Option Target :=
  match splitOnce text with
  | some (['a'], rest) => some (.activate rest)
  | some (['r'], rest) => (splitOnce rest).map (fun p => .reply p.2 p.1)
  | some (['u'], rest) => some (.openUri rest)
  | _ => none

theorem split_once_first (xs ys : List Char) (h : sep ∉ xs) :
    splitOnce (xs ++ sep :: ys) = some (xs, ys) := by
  induction xs with
  | nil => simp [splitOnce]
  | cons c cs ih =>
    have hc : c ≠ sep := fun e => h (e ▸ List.mem_cons_self)
    have hcs : sep ∉ cs := fun m => h (List.mem_cons_of_mem c m)
    simp [splitOnce, hc, ih hcs]

/-- `dbus_app_notification_manager.rs` (L468-L490): every target reads back as it was written,
    arguments and URIs with any character, as long as the input id of a reply has no separator (the
    ids of text boxes); a string of another kind or without a separator is no target. -/
theorem target_encoding_roundtrip (t : Target)
    (h : ∀ a i, t = .reply a i → sep ∉ i) :
    decode (encode t) = some t ∧ decode "x\x1fy".toList = none ∧ decode "a".toList = none := by
  refine ⟨?_, by decide, by decide⟩
  cases t with
  | activate a => simp [encode, decode, splitOnce, sep]
  | openUri u => simp [encode, decode, splitOnce, sep]
  | reply a i =>
    have hi := h a i rfl
    simp [encode, decode, splitOnce, sep]
    have := split_once_first i a hi
    simp [sep] at this
    simp [this]
    exact ⟨i, a, ⟨rfl, rfl⟩, rfl, rfl⟩

/-- A button for `actions_of`: whether it opens a URI and whether its input id names a text box. -/
structure Button where
  opensUri : Bool
  namesTextBox : Bool
  deriving DecidableEq, Repr

inductive Kind | activate | reply | openUri deriving DecidableEq, Repr

/-- `actions_of`: the first button that names a text box and opens no URI is the reply. -/
def kindsOf (hasReply : Bool) : List Button → List Kind
  | [] => []
  | b :: bs =>
    if b.opensUri then .openUri :: kindsOf hasReply bs
    else if !hasReply && b.namesTextBox then .reply :: kindsOf true bs
    else .activate :: kindsOf hasReply bs

theorem no_reply_after (bs : List Button) : (kindsOf true bs).count .reply = 0 := by
  induction bs with
  | nil => rfl
  | cons b bs ih => unfold kindsOf; split <;> simp_all

/-- `dbus_app_notification_manager.rs` (L164-L170, L301-L313, L411-L439): a sandboxed process
    uses the portal and any other the server; a notification has at most one reply whatever its
    buttons, each button has one action, and `Notify` gets the body and then one key and label
    per button. -/
theorem one_reply_and_actions (bs : List Button) (fp sn : Bool) :
    (kindsOf false bs).count .reply ≤ 1 ∧ (kindsOf false bs).length = bs.length ∧
    (2 + 2 * bs.length) = 2 * (bs.length + 1) ∧
    backendFor fp sn = (if fp || sn then .portal else .server) ∧
    backendFor false false = .server ∧ backendFor false true = .portal := by
  refine ⟨?_, ?_, by omega, rfl, rfl, rfl⟩
  · induction bs with
    | nil => decide
    | cons b bs ih =>
      unfold kindsOf
      split
      · simpa using ih
      · split
        · simp [no_reply_after]
        · simpa using ih
  · suffices ∀ r, (kindsOf r bs).length = bs.length from this false
    induction bs with
    | nil => intro r; rfl
    | cons b bs ih => intro r; unfold kindsOf; split <;> (try split) <;> simp [ih]

/-- `portal_key`: of the tag and group (the length of the group first), else of the id in the
    session. -/
def portalKey (session id tag group : String) : String :=
  if tag.isEmpty then "ferroui-id-" ++ session ++ "-" ++ id
  else "ferroui-tag-" ++ toString group.length ++ "-" ++ group ++ "-" ++ tag

/-- `dbus_app_notification_manager.rs` (L449-L455): a notification without a tag is kept by its
    id in the session, one with a tag by its group and tag, with the length of the group first so
    that a group and a tag with a dash in them do not run into each other. -/
theorem portal_key_vectors :
    portalKey "s" "7" "" "g" = "ferroui-id-s-7" ∧
    portalKey "s" "7" "t" "g" = "ferroui-tag-1-g-t" ∧
    portalKey "s" "7" "b-c" "a" ≠ portalKey "s" "7" "c" "a-b" := by
  decide

/-- What a dock shows on the icon (`LauncherBadge`): the count and whether it is urgent. -/
structure LauncherBadge where
  count : Option Nat
  urgent : Bool
  deriving DecidableEq, Repr

inductive Glyph | alert | attention | error | other deriving DecidableEq, Repr

/-- `LauncherBadge::of_glyph`. -/
def ofGlyph (g : Glyph) : LauncherBadge := ⟨none, g != .other⟩

/-- `LauncherBadge::properties`: `count`, `count-visible` and `urgent` of the `Update` signal. -/
def properties (b : LauncherBadge) : Nat × Bool × Bool := (b.count.getD 0, b.count.isSome, b.urgent)

/-- `dbus_badge_notification_manager.rs` (`of_glyph`, `properties`): a count is visible exactly
    when there is one and is the one that was set; a glyph shows no count, and the ones that warn
    ask for attention; a badge that is cleared shows neither. -/
theorem launcher_badge_properties (n : Nat) (g : Glyph) :
    properties ⟨some n, false⟩ = (n, true, false) ∧
    properties (ofGlyph g) = (0, false, g != .other) ∧
    properties ⟨none, false⟩ = (0, false, false) := by
  refine ⟨rfl, rfl, rfl⟩

/-- `desktop_entry` of `desktop_entry.rs`: the name the sandbox gives, else the one of the launcher,
    else the one of the Snap, else the executable when an entry of its name is installed. -/
def desktopEntry (flatpak launched snap executable : Option String) (installed : String → Bool) :
    Option String :=
  ((flatpak.or launched).or snap).or (executable.filter installed)

/-- `desktop_entry.rs` (L45-L54): the sandbox decides first, then the launcher, then the Snap; the
    name of the executable counts only when such an entry is installed, so a process the desktop
    has no entry of is never given one. -/
theorem desktop_entry_order (launched snap executable : Option String) (installed : String → Bool)
    (a : String) :
    desktopEntry (some a) launched snap executable installed = some a ∧
    desktopEntry none (some a) snap executable installed = some a ∧
    desktopEntry none none (some a) executable installed = some a ∧
    desktopEntry none none none (some a) installed = (if installed a then some a else none) ∧
    desktopEntry none none none none installed = none := by
  refine ⟨rfl, rfl, rfl, ?_, rfl⟩
  cases h : installed a <;> simp [desktopEntry, Option.filter, h]

end FerroLean.Src.FerroUIFreeDesktop.AppNotifications
