/-!
  # src/Browser/FerroUI.Browser :: notifications (#1276, #1868)

  The notifications of the page: the buttons and flags the service hands
  `NotificationHelper.show` (`interop/notification_helper.rs`, `browser_app_notification_manager.rs`)
  and how the page reads them back (`webapp/modules/ferroui/notifications.ts`); the permission
  codes and the setting; the removals and the notifications they match
  (`matchesRemoval` of `notificationData.ts`); the tag of the browser (`browserTag`), the click of a
  notification (`clickOf`), and the images the page loads (`web_image`).

  Strings are lists of characters where their characters matter.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.AppNotifications

/-- A button as the page shows it: content, arguments, icon and invoke URI ("" for none), and "1"
    when the page handles the click without coming to the front. -/
structure Button where
  content : String
  argument : String
  icon : String
  uri : String
  background : String
  deriving DecidableEq, Repr

/-- `show` of the page in the service: five strings for each button. -/
def flatten : List Button → List String
  | [] => []
  | b :: bs => b.content :: b.argument :: b.icon :: b.uri :: b.background :: flatten bs

/-- The loop of `NotificationHelper.show` in `notifications.ts`: five strings each while five are
    left (`index + 4 < buttons.length`). -/
def parse : List String → List Button
  | a :: b :: c :: d :: e :: rest => ⟨a, b, c, d, e⟩ :: parse rest
  | _ => []

/-- `interop/notification_helper.rs` (L25-L33) with `notifications.ts` (L87-L92): the page reads
    back exactly the buttons the service handed over, in their order, with five strings each; a
    trailing group of fewer than five strings is no button. -/
theorem helper_show_buttons_roundtrip (bs : List Button) (w x y z : String) :
    parse (flatten bs) = bs ∧ (flatten bs).length = 5 * bs.length ∧ parse [w, x, y, z] = [] := by
  refine ⟨?_, ?_, rfl⟩
  · induction bs with
    | nil => rfl
    | cons b bs ih => simp [flatten, parse, ih]
  · induction bs with
    | nil => rfl
    | cons b bs ih => simp [flatten, ih]; omega

inductive Permission | granted | denied | default deriving DecidableEq, Repr

/-- `NotificationHelper.permission` of `notifications.ts`. -/
def permissionCode (p : String) : Nat := if p = "granted" then 0 else if p = "denied" then 1 else 2

/-- `permission` of the page in the service. -/
def permissionOf (code : Nat) : Permission :=
  if code = 0 then .granted else if code = 1 then .denied else .default

inductive Setting | unsupported | enabled | disabledForUser | notDetermined deriving DecidableEq, Repr

/-- `setting` of the service. -/
def setting (hasApi : Bool) (p : Permission) : Setting :=
  if !hasApi then .unsupported
  else match p with
    | .granted => .enabled
    | .denied => .disabledForUser
    | .default => .notDetermined

/-- `interop/notification_helper.rs` (L17-L19) with `notifications.ts` (L59-L64) and
    `browser_app_notification_manager.rs` (L205-L211, L359-L368): `granted` and `denied` cross the
    binding as 0 and 1 and read back as they were, any other state (`default`) is not asked yet; a
    page without the Notifications API is unsupported whatever it reports. -/
theorem helper_permission_codes (p : Permission) :
    permissionOf (permissionCode "granted") = .granted ∧
    permissionOf (permissionCode "denied") = .denied ∧
    permissionOf (permissionCode "default") = .default ∧
    setting false p = .unsupported ∧ setting true .granted = .enabled ∧
    setting true .denied = .disabledForUser ∧ setting true .default = .notDetermined := by
  refine ⟨by decide, by decide, by decide, rfl, rfl, rfl, rfl⟩

/-- The flags of `show`: 1 silent, 2 until the user closes it, 4 a round icon. -/
def showFlags (silent requireInteraction round : Bool) : Nat :=
  (if silent then 1 else 0) + (if requireInteraction then 2 else 0) + (if round then 4 else 0)

/-- `(flags & 1) !== 0`, `(flags & 2) !== 0` and `(flags & 4) !== 0` of `notifications.ts`. -/
def readFlags (flags : Nat) : Bool × Bool × Bool :=
  (flags % 2 == 1, (flags / 2) % 2 == 1, (flags / 4) % 2 == 1)

/-- `notifications.ts` (L95-L101) with `browser_app_notification_manager.rs` (L101-L136, L236):
    the page reads the three flags as the service set them; a notification is silent when muted or
    when its display is suppressed, and stays until closed for every scenario but the default and
    for one with text boxes. -/
theorem ts_show_flags_roundtrip (silent stays round : Bool) :
    readFlags (showFlags silent stays round) = (silent, stays, round) := by
  cases silent <;> cases stays <;> cases round <;> decide

/-- The data a notification of the page carries: whether it is FerroUI's, its page, id, tag and
    group. -/
structure Data where
  own : Bool
  session : String
  id : Nat
  tag : String
  group : String
  deriving DecidableEq, Repr

/-- `matchesRemoval` of `notificationData.ts`. -/
def matchesRemoval (d : Data) (kind : Nat) (session : String) (id : Nat) (tag group : String) : Bool :=
  if !d.own then false
  else if kind = 0 then d.session == session && d.id == id
  else if kind = 1 then d.tag == tag
  else if kind = 2 then d.tag == tag && d.group == group
  else if kind = 3 then d.group == group
  else kind == 4

/-- The removals of the service and the arguments `remove` of the page hands the helper. -/
inductive Removal
  | id (n : Nat)
  | tag (t : String)
  | tagAndGroup (t g : String)
  | group (g : String)
  | all
  deriving DecidableEq, Repr

def removeArgs : Removal → Nat × Nat × String × String
  | .id n => (0, n, "", "")
  | .tag t => (1, 0, t, "")
  | .tagAndGroup t g => (2, 0, t, g)
  | .group g => (3, 0, "", g)
  | .all => (4, 0, "", "")

/-- What a removal means for a notification of the page `session`. -/
def intended (session : String) (d : Data) : Removal → Bool
  | .id n => d.own && d.session == session && d.id == n
  | .tag t => d.own && d.tag == t
  | .tagAndGroup t g => d.own && d.tag == t && d.group == g
  | .group g => d.own && d.group == g
  | .all => d.own

/-- `notificationData.ts` (L54-L62) with `browser_app_notification_manager.rs` (L246-L254): every
    removal of the service closes exactly the notifications it means: by id only those of this
    page, by tag in every group, by tag and group, by group, or all; notifications of others never
    match, and an unknown kind matches nothing. -/
theorem ts_matches_removal (session : String) (d : Data) (r : Removal) :
    (match removeArgs r with
     | (k, n, t, g) => matchesRemoval d k session n t g) = intended session d r ∧
    matchesRemoval { d with own := false } 4 session 0 "" "" = false ∧
    matchesRemoval d 7 session 0 "" "" = false := by
  refine ⟨?_, rfl, ?_⟩
  · cases r <;> cases d with
    | mk own s i t g => cases own <;> simp [removeArgs, matchesRemoval, intended]
  · cases d with
    | mk own s i t g => cases own <;> simp [matchesRemoval]

/-- `escapeTagPart`: `%` as `%25`, `:` as `%3A`. -/
def escapePart : List Char → List Char
  | [] => []
  | c :: cs =>
    (if c = '%' then "%25".toList else if c = ':' then "%3A".toList else [c]) ++ escapePart cs

/-- `browserTag`: of the id in the page without a tag, else of the group and the tag. -/
def browserTag (session id : List Char) (tag group : List Char) : List Char :=
  if tag = [] then "ferroui#".toList ++ session ++ '#' :: id
  else "ferroui:".toList ++ escapePart group ++ ':' :: escapePart tag

/-- `notificationData.ts` (L39-L49): an escaped part never holds a `:`, so the tag of a group and
    a tag splits back at its one `:` after the prefix and no group and tag run into each other; a
    notification without a tag has a tag of its id in its page, never one of a tag. -/
theorem ts_browser_tag (s : List Char) :
    ':' ∉ escapePart s ∧
    browserTag "s1".toList "7".toList [] [] = "ferroui#s1#7".toList ∧
    browserTag "s".toList "1".toList "a:b".toList "g".toList = "ferroui:g:a%3Ab".toList ∧
    browserTag "s".toList "1".toList "b".toList "g:a".toList = "ferroui:g%3Aa:b".toList ∧
    browserTag "s".toList "1".toList "b".toList "g:a".toList ≠
      browserTag "s".toList "1".toList "a:b".toList "g".toList := by
  refine ⟨?_, by decide, by decide, by decide, by decide⟩
  induction s with
  | nil => simp [escapePart]
  | cons c cs ih =>
    simp only [escapePart, List.mem_append, not_or]
    refine ⟨?_, ih⟩
    split
    · decide
    · split
      · decide
      · simp; rename_i h1 h2; exact fun h => h2 h.symm

/-- `clickOf` of `notificationData.ts`: the button at the index of the action, else the
    notification's arguments; `none` for a notification of others. -/
def clickOf (own : Bool) (argument : String) (buttons : List (String × String)) (action : Option Nat) :
    Option (String × String) :=
  if !own then none
  else match action.bind (fun i => buttons[i]?) with
    | some b => some b
    | none => some (argument, "")

/-- `notificationData.ts` (L66-L77): a click on a button delivers that button's arguments and
    opens its URI; a click on the body, or on an action of no button, delivers the arguments of the
    notification and opens nothing; a notification of others is no click of FerroUI. -/
theorem ts_click_of (argument : String) (buttons : List (String × String)) (i : Nat)
    (h : i < buttons.length) :
    clickOf true argument buttons (some i) = some (buttons.get ⟨i, h⟩) ∧
    clickOf true argument buttons none = some (argument, "") ∧
    clickOf true argument buttons (some buttons.length) = some (argument, "") ∧
    clickOf false argument buttons (some i) = none := by
  refine ⟨?_, rfl, ?_, rfl⟩
  · simp [clickOf, List.getElem?_eq_getElem h]
  · simp [clickOf]

/-- A page of the service worker: whether it is in front and whether the user sees it. -/
structure Page where
  url : String
  focused : Bool
  visible : Bool
  deriving DecidableEq, Repr

/-- `pageOf` of `notificationData.ts`: of the pages the worker controls, else of the pages of the
    origin below its scope, the one in front, else one the user sees, else the first. -/
def pageOf (controlled others : List Page) (inScope : Page → Bool) : Option Page :=
  let pages := if controlled.isEmpty then others.filter inScope else controlled
  ((pages.find? (·.focused)).or (pages.find? (·.visible))).or pages.head?

/-- `notificationData.ts` (`pageOf`): a click goes to a page the worker controls or, when it
    controls none, to one below its scope, never to a page of another application of the origin;
    with no such page a page is opened; the page in front wins. -/
theorem ts_page_of (controlled others : List Page) (inScope : Page → Bool) (p : Page) :
    (pageOf controlled others inScope = some p →
      p ∈ controlled ∨ (controlled = [] ∧ p ∈ others ∧ inScope p = true)) ∧
    (pageOf [] others inScope = none ↔ ∀ q ∈ others, inScope q = false) ∧
    pageOf [⟨"a", false, true⟩, ⟨"b", true, true⟩] others inScope = some ⟨"b", true, true⟩ := by
  have member : ∀ (pages : List Page),
      ((pages.find? (·.focused)).or (pages.find? (·.visible))).or pages.head? = some p → p ∈ pages := by
    intro pages h
    rcases Option.or_eq_some_iff.mp h with h | ⟨_, h⟩
    · rcases Option.or_eq_some_iff.mp h with h | ⟨_, h⟩
      · exact List.mem_of_find?_eq_some h
      · exact List.mem_of_find?_eq_some h
    · exact List.mem_of_mem_head? h
  refine ⟨fun h => ?_, ?_, rfl⟩
  · cases controlled with
    | nil =>
      have := member _ h
      simp only [List.isEmpty_nil, ite_true, List.mem_filter] at this
      exact Or.inr ⟨rfl, this⟩
    | cons c cs => exact Or.inl (member _ h)
  · simp only [pageOf, List.isEmpty_nil, ite_true, Option.or_eq_none_iff, List.head?_eq_none_iff,
      List.filter_eq_nil_iff, Bool.not_eq_true]
    refine ⟨fun h => h.2, fun h => ⟨?_, h⟩⟩
    have none_left : others.filter inScope = [] :=
      List.filter_eq_nil_iff.mpr (fun q hq => by simp [h q hq])
    simp [none_left]

/-- A function the page calls: `Fn` or `FnMut`, and the types of its arguments. -/
structure PageFunction where
  changes : Bool
  arguments : List String
  deriving DecidableEq

/-- The name what calls it is exported by: nothing of its kind. -/
def PageFunction.exported (f : PageFunction) : List String := f.arguments

/-- `ActivatedFunction` (`browser_app_notification_manager.rs`): functions of one kind are told apart
    by their names, and two kinds of the same arguments are not. -/
theorem functions_of_one_kind_have_names_of_their_own :
    (∀ f g : PageFunction, f.changes = g.changes → f.exported = g.exported → f = g) ∧
    (∃ f g : PageFunction, f ≠ g ∧ f.exported = g.exported) := by
  constructor
  · intro f g kind name
    cases f; cases g
    simp_all [PageFunction.exported]
  · exact ⟨⟨true, ["String"]⟩, ⟨false, ["String"]⟩, by decide, rfl⟩

end FerroLean.Src.Browser.FerroUIBrowser.AppNotifications
