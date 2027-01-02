/-!
  # FerroLean.Src.FerroUIControlsWebView.FrameAccess

  What a page in the browser may keep (`src/FerroUI.Controls.WebView/engines/browser.js`, `allow`,
  #2672).

  1. `only_a_document_of_the_application_has_no_sandbox`: a frame is without a sandbox exactly for
     a `blob:` address in the mode for documents, which only the application can make.
  2. `no_page_of_the_application_keeps_its_origin`: a page keeps its origin only when it was asked
     for, over HTTP, and when it is another one than that of the application: with scripts and that
     origin it could take the sandbox away.
  3. `nothing_else_loads_as_a_document`: the mode for documents loads nothing else.
-/

namespace FerroLean.Src.FerroUIControlsWebView.FrameAccess

/-- `WebViewFrameAccess`. -/
inductive Access
  | isolated
  | ownOrigin
  | document
  deriving DecidableEq, Repr

inductive Scheme
  | http
  | blob
  | other
  deriving DecidableEq, Repr

/-- An address as `allow` sees it; a document that is given as text has none. -/
structure Target where
  scheme : Scheme
  isApplicationOrigin : Bool
  deriving DecidableEq, Repr

inductive Sandbox
  | none
  | scripts
  | scriptsAndOrigin
  deriving DecidableEq, Repr

structure Frame where
  sandbox : Sandbox
  loads : Bool
  deriving DecidableEq, Repr

def allow (access : Access) (target : Option Target) : Frame :=
  if access = .document ∧ target.any (·.scheme = .blob) then ⟨.none, true⟩
  else
    let own := access = .ownOrigin ∧ target.any (fun t => t.scheme = .http && !t.isApplicationOrigin)
    ⟨if own then .scriptsAndOrigin else .scripts, access ≠ .document⟩

theorem only_a_document_of_the_application_has_no_sandbox (access : Access)
    (target : Option Target) :
    (allow access target).sandbox = .none ↔
      access = .document ∧ ∃ t, target = some t ∧ t.scheme = .blob := by
  rcases target with _ | ⟨scheme, own⟩
  · cases access <;> simp [allow]
  · cases access <;> cases scheme <;> cases own <;> simp [allow]

theorem no_page_of_the_application_keeps_its_origin (access : Access) (target : Option Target) :
    (allow access target).sandbox = .scriptsAndOrigin ↔
      access = .ownOrigin ∧
        ∃ t, target = some t ∧ t.scheme = .http ∧ t.isApplicationOrigin = false := by
  rcases target with _ | ⟨scheme, own⟩
  · cases access <;> simp [allow]
  · cases access <;> cases scheme <;> cases own <;> simp [allow]

theorem nothing_else_loads_as_a_document (target : Option Target) :
    (allow .document target).loads = true → (allow .document target).sandbox = .none := by
  rcases target with _ | ⟨scheme, own⟩
  · simp [allow]
  · cases scheme <;> cases own <;> simp [allow]

end FerroLean.Src.FerroUIControlsWebView.FrameAccess
