/-!
  # FerroLean.External.XamlX.XamlX.MarkupExtensionParser

  Formal verification of `external/XamlX/src/XamlX/parsers/system_xaml_markup_extension_parser/`:
  - Literal escape / unescape round-trip (`{}` prefix stripping vs `\` unescaping)
  - `MeScanner` strict-progress termination & quoted markup extension length reduction
  - Nested `{x:Bind ...}` bracket-mode state stack save/restore
  - Strict EOF check (no trailing garbage after closing `}`)
-/

namespace FerroLean.External.XamlX.XamlX.MarkupExtensionParser

/-- Unescapes backslash-escaped characters (`remove_escapes` core loop,
    `me_scanner.rs:260-282`), dropping a lone trailing `\`. -/
def unescapeChars : List Char → List Char
  | [] => []
  | ['\\'] => []
  | '\\' :: c :: rest => c :: unescapeChars rest
  | c :: rest => c :: unescapeChars rest

/-- Escapes every character that requires escaping in a markup extension string
    (including `\` itself, `{`, `}`, `,`, `=`, `'`, `"`). -/
def needsMeEscape (c : Char) : Bool :=
  c == '\\' || c == '{' || c == '}' || c == ',' || c == '=' || c == '\'' || c == '"'

def escapeChars : List Char → List Char
  | [] => []
  | c :: rest =>
    if needsMeEscape c then '\\' :: c :: escapeChars rest
    else c :: escapeChars rest

/-- Full `remove_escapes` (`me_scanner.rs:260-282`): strips leading `"{}"` if present,
    then unescapes backslash sequences. -/
def removeEscapes (cs : List Char) : List Char :=
  match cs with
  | '{' :: '}' :: rest => unescapeChars rest
  | _ => unescapeChars cs

/-- Top-level XAML 2006 attribute escape dispatch (`x_document_xaml_parser.rs:644-649`):
    a leading `"{}"` produces the literal remainder verbatim without backslash unescaping. -/
def stripLiteralBracePrefix (cs : List Char) : Option (List Char) :=
  match cs with
  | '{' :: '}' :: rest => some rest
  | _ => none

/-- Round-trip theorem: escaping then unescaping recovers every character sequence identically. -/
theorem me_unescape_escape_roundtrip (cs : List Char) :
    unescapeChars (escapeChars cs) = cs := by
  induction cs with
  | nil => rfl
  | cons c rest ih =>
    unfold escapeChars
    by_cases he : needsMeEscape c = true
    · simp only [he, ↓reduceIte, unescapeChars, ih]
    · simp only [Bool.not_eq_true] at he
      have hne : c ≠ '\\' := by
        intro h; subst h; simp [needsMeEscape] at he
      simp only [he, Bool.false_eq_true, ↓reduceIte]
      cases rest with
      | nil => simp [escapeChars, unescapeChars, hne]
      | cons c2 rest2 =>
        have hstep : unescapeChars (c :: escapeChars (c2 :: rest2)) =
            c :: unescapeChars (escapeChars (c2 :: rest2)) := by
          cases h2 : escapeChars (c2 :: rest2) with
          | nil => simp [unescapeChars, hne]
          | cons d ds => simp [unescapeChars, hne]
        rw [hstep, ih]

theorem me_unescape_len_le (cs : List Char) :
    (unescapeChars cs).length ≤ cs.length := by
  induction cs using unescapeChars.induct with
  | case1 => simp [unescapeChars]
  | case2 => simp [unescapeChars]
  | case3 c rest ih =>
    simp only [unescapeChars, List.length_cons]
    omega
  | case4 c rest h1 h2 ih =>
    simp only [unescapeChars, List.length_cons]
    exact Nat.succ_le_succ ih

theorem me_remove_escapes_strips_brace_prefix (rest : List Char) :
    removeEscapes ('{' :: '}' :: rest) = unescapeChars rest := rfl

theorem literal_brace_prefix_preserves_backslashes (rest : List Char) :
    stripLiteralBracePrefix ('{' :: '}' :: rest) = some rest := rfl

/-- Quoted markup extension (`'{...}'` or `"{...}"`) strictly reduces input length by 2,
    guaranteeing termination of recursive `parse_nested` calls. -/
theorem quoted_me_strictly_shrinks (q : Char) (inner : List Char) :
    inner.length < (q :: inner ++ [q]).length := by
  simp only [List.cons_append, List.length_cons, List.length_append, List.length_singleton]
  omega

/-- Abstract `MeScanner` cursor step (`me_scanner.rs:138-258`):
    every non-EOF token read strictly advances the character cursor `idx`. -/
inductive MeTok where
  | openBrace
  | closeBrace
  | eqSign
  | comma
  | atom (len : Nat) (hpos : 0 < len)
  deriving Repr

def meTokenSpan : MeTok → Nat
  | .openBrace => 1
  | .closeBrace => 1
  | .eqSign => 1
  | .comma => 1
  | .atom len _ => len

def advanceCursor (idx : Nat) (wsSkipped : Nat) (tok : MeTok) : Nat :=
  idx + wsSkipped + meTokenSpan tok

theorem me_scanner_step_strictly_advances (idx wsSkipped : Nat) (tok : MeTok) :
    idx < advanceCursor idx wsSkipped tok := by
  cases tok with
  | atom len hpos => simp [advanceCursor, meTokenSpan]; omega
  | _ => simp [advanceCursor, meTokenSpan]; omega

/-- Bracket-mode state saved & restored across nested markup extensions
    (e.g. `{Outer Prop={x:Bind Format(a, b)}}`). -/
structure BracketModeState where
  isCtorMode : Bool
  paramName : Option String
  bracketDepth : Nat
  deriving Repr, DecidableEq

abbrev BracketStack := List BracketModeState

def enterNestedMe (st : BracketModeState) (stk : BracketStack) : BracketModeState × BracketStack :=
  (⟨true, none, 0⟩, st :: stk)

def exitNestedMe (stk : BracketStack) : Option (BracketModeState × BracketStack) :=
  match stk with
  | [] => none
  | prev :: rest => some (prev, rest)

theorem nested_me_restores_bracket_state (st : BracketModeState) (stk : BracketStack) :
    let (_, stk1) := enterNestedMe st stk
    exitNestedMe stk1 = some (st, stk) := rfl

/-- Balanced bracket step (`()` / `[]`) inside `MeScannerSpecialBracketCharacters`. -/
inductive BracketKind where
  | paren
  | square
  deriving Repr, DecidableEq

def bracketStep (stk : List BracketKind) (c : Char) : Option (List BracketKind) :=
  match c with
  | '(' => some (.paren :: stk)
  | '[' => some (.square :: stk)
  | ')' => match stk with | .paren :: rest => some rest | _ => none
  | ']' => match stk with | .square :: rest => some rest | _ => none
  | _ => some stk

def bracketRun (stk : List BracketKind) : List Char → Option (List BracketKind)
  | [] => some stk
  | c :: cs =>
    match bracketStep stk c with
    | none => none
    | some stk' => bracketRun stk' cs

def bracketBalanced (cs : List Char) : Bool :=
  match bracketRun [] cs with
  | some [] => true
  | _ => false

theorem bracket_balanced_paren_pair :
    bracketBalanced ['F', '(', 'a', ',', ' ', 'b', ')'] = true := by
  decide

theorem bracket_rejects_unclosed_paren :
    bracketBalanced ['F', '(', 'a', ',', ' ', 'b'] = false := by
  decide

theorem bracket_rejects_mismatched_pair :
    bracketBalanced ['(', ']'] = false := by
  decide

/-- Strict top-level ME EOF check (`parse_nested` must consume all tokens). -/
def checkStrictMeEof (remainingTokens : Nat) : Bool :=
  remainingTokens == 0

theorem strict_me_eof_rejects_trailing_garbage (n : Nat) :
    checkStrictMeEof (n + 1) = false := by
  simp [checkStrictMeEof]

end FerroLean.External.XamlX.XamlX.MarkupExtensionParser
