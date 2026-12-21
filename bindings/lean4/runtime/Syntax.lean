import FerroUI.Frame
import FerroUI.Builders

/-!
  # FerroUI Declarative React-Like Syntax (`rsx!` and JSX `ui!`) in Lean 4

  Uses Lean 4's hygienic metaprogramming (`declare_syntax_cat`, `syntax`, `macro_rules`) with
  ZERO `import Lean` overhead to compile both Rust-style `rsx! { ... }` AND JSX-style
  `ui! { <.../> }` directly into statically type-checked `Builder cls` chains!

  Every property, event, enum dot-shorthand (`.horizontal`), and class membership proof
  (`by decide`) is checked by Lean 4's kernel at compile time:

  ```lean
  -- Rust-style rsx! syntax (matching samples/SevenGuis/Macros):
  rsx! {
    StackPanel { orientation: .horizontal, spacing: 8.0, margin: "16",
      TextBox { name: "Count", text: toString n, isReadOnly: true, width: 80.0 },
      Button { name: "Increment", onClick: inc, "Count" }
    }
  }

  -- JSX/React-style ui! syntax (supports boolean shorthand, conditionals, and loops):
  ui! {
    <StackPanel orientation={.horizontal} spacing={8.0} margin="16">
      <TextBox name="Count" text={toString n} isReadOnly width={80.0} />
      <Button name="Increment" onClick={inc}>"Count"</Button>
    </StackPanel>
  }
  ```
-/

namespace FerroUI

/-- Custom syntax categories for Rust-style `rsx!`. -/
declare_syntax_cat ferro_rsx_node
declare_syntax_cat ferro_rsx_item

syntax ident ":" term : ferro_rsx_item
syntax ferro_rsx_node : ferro_rsx_item
syntax str : ferro_rsx_item
syntax "{" term "}" : ferro_rsx_item
syntax "{" "..." term "}" : ferro_rsx_item
syntax "if" term "then" ferro_rsx_node ("else" ferro_rsx_node)? : ferro_rsx_item
syntax "for" ident "in" term "=>" ferro_rsx_node : ferro_rsx_item

syntax ident "{" sepBy(ferro_rsx_item, ",", ",", allowTrailingSep) "}" : ferro_rsx_node

syntax "ferro_expand_rsx_node% " ferro_rsx_node : term
syntax "ferro_expand_rsx_item% " term " => " ferro_rsx_item : term
syntax "rsx!" "{" ferro_rsx_node "}" : term

macro_rules
  | `(rsx! { $n:ferro_rsx_node }) => `(ferro_expand_rsx_node% $n)
  | `(ferro_expand_rsx_node% $tag:ident { $items,* }) => do
    let buildIdent := Lean.mkIdentFrom tag (tag.getId ++ `build)
    let mut bExpr ← `($buildIdent)
    for it in items.getElems do
      bExpr ← `(ferro_expand_rsx_item% $bExpr => $it)
    `(FerroUI.Builder.toVNode $bExpr)
  | `(ferro_expand_rsx_item% $b:term => $k:ident : $v:term) =>
    `(($b).$k $v)
  | `(ferro_expand_rsx_item% $b:term => $n:ferro_rsx_node) =>
    `(FerroUI.Builder.child $b (ferro_expand_rsx_node% $n))
  | `(ferro_expand_rsx_item% $b:term => $s:str) =>
    `(FerroUI.Builder.textChild $b $s)
  | `(ferro_expand_rsx_item% $b:term => { $t:term }) =>
    `(FerroUI.Builder.child $b $t)
  | `(ferro_expand_rsx_item% $b:term => { ... $t:term }) =>
    `(FerroUI.Builder.children $b $t)
  | `(ferro_expand_rsx_item% $b:term => if $c:term then $t:ferro_rsx_node) =>
    `(if $c then FerroUI.Builder.child $b (ferro_expand_rsx_node% $t) else $b)
  | `(ferro_expand_rsx_item% $b:term => if $c:term then $t:ferro_rsx_node else $e:ferro_rsx_node) =>
    `(if $c then FerroUI.Builder.child $b (ferro_expand_rsx_node% $t) else FerroUI.Builder.child $b (ferro_expand_rsx_node% $e))
  | `(ferro_expand_rsx_item% $b:term => for $x:ident in $xs:term => $body:ferro_rsx_node) =>
    `(FerroUI.Builder.children $b (($xs).map fun $x => ferro_expand_rsx_node% $body))

/-- Custom syntax categories for React/JSX-style `ui!`. -/
declare_syntax_cat ferro_jsx_node
declare_syntax_cat ferro_jsx_attr
declare_syntax_cat ferro_jsx_child

syntax ident "=" "{" term "}" : ferro_jsx_attr
syntax ident "=" str : ferro_jsx_attr
syntax ident : ferro_jsx_attr

syntax "<" ident ferro_jsx_attr* "/>" : ferro_jsx_node
syntax "<" ident ferro_jsx_attr* ">" ferro_jsx_child* "</" ident ">" : ferro_jsx_node

syntax ferro_jsx_node : ferro_jsx_child
syntax str : ferro_jsx_child
syntax "{" term "}" : ferro_jsx_child
syntax "{" "..." term "}" : ferro_jsx_child
syntax "{" "if" term "then" ferro_jsx_node ("else" ferro_jsx_node)? "}" : ferro_jsx_child
syntax "{" "for" ident "in" term "=>" ferro_jsx_node "}" : ferro_jsx_child

syntax "ferro_expand_jsx_node% " ferro_jsx_node : term
syntax "ferro_expand_jsx_attr% " term " => " ferro_jsx_attr : term
syntax "ferro_expand_jsx_child% " term " => " ferro_jsx_child : term
syntax "ui!" "{" ferro_jsx_node "}" : term

macro_rules
  | `(ui! { $n:ferro_jsx_node }) => `(ferro_expand_jsx_node% $n)
  | `(ferro_expand_jsx_node% < $tag:ident $attrs* />) => do
    let buildIdent := Lean.mkIdentFrom tag (tag.getId ++ `build)
    let mut bExpr ← `($buildIdent)
    for a in attrs do
      bExpr ← `(ferro_expand_jsx_attr% $bExpr => $a)
    `(FerroUI.Builder.toVNode $bExpr)
  | `(ferro_expand_jsx_node% < $tag:ident $attrs* > $children* </ $closeTag:ident >) => do
    if tag.getId != closeTag.getId then
      Lean.Macro.throwErrorAt closeTag s!"Mismatched JSX closing tag </{closeTag.getId}>, expected </{tag.getId}>"
    let buildIdent := Lean.mkIdentFrom tag (tag.getId ++ `build)
    let mut bExpr ← `($buildIdent)
    for a in attrs do
      bExpr ← `(ferro_expand_jsx_attr% $bExpr => $a)
    for c in children do
      bExpr ← `(ferro_expand_jsx_child% $bExpr => $c)
    `(FerroUI.Builder.toVNode $bExpr)
  | `(ferro_expand_jsx_attr% $b:term => $k:ident = { $v:term }) =>
    `(($b).$k $v)
  | `(ferro_expand_jsx_attr% $b:term => $k:ident = $s:str) =>
    `(($b).$k $s)
  | `(ferro_expand_jsx_attr% $b:term => $k:ident) =>
    `(($b).$k true)
  | `(ferro_expand_jsx_child% $b:term => $n:ferro_jsx_node) =>
    `(FerroUI.Builder.child $b (ferro_expand_jsx_node% $n))
  | `(ferro_expand_jsx_child% $b:term => $s:str) =>
    `(FerroUI.Builder.textChild $b $s)
  | `(ferro_expand_jsx_child% $b:term => { $t:term }) =>
    `(FerroUI.Builder.child $b $t)
  | `(ferro_expand_jsx_child% $b:term => { ... $t:term }) =>
    `(FerroUI.Builder.children $b $t)
  | `(ferro_expand_jsx_child% $b:term => { if $c:term then $t:ferro_jsx_node }) =>
    `(if $c then FerroUI.Builder.child $b (ferro_expand_jsx_node% $t) else $b)
  | `(ferro_expand_jsx_child% $b:term => { if $c:term then $t:ferro_jsx_node else $e:ferro_jsx_node }) =>
    `(if $c then FerroUI.Builder.child $b (ferro_expand_jsx_node% $t) else FerroUI.Builder.child $b (ferro_expand_jsx_node% $e))
  | `(ferro_expand_jsx_child% $b:term => { for $x:ident in $xs:term => $body:ferro_jsx_node }) =>
    `(FerroUI.Builder.children $b (($xs).map fun $x => ferro_expand_jsx_node% $body))

end FerroUI
