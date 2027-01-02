/-!
  # FerroUI.OpenXml.Encryption: blocks that are encrypted in a chain

  The model of `encrypt_chain`, `decrypt_chain`, `mix` and `sized` in `cipher.rs`, and of the
  base64 text of `agile.rs`. The cipher of one block is a pair of functions of which one takes the
  other back: that AES is such a pair is not proven here.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.CipherChain

/-- `encrypt_chain`: every block is mixed with the encrypted one before it. -/
def encryptChain {Block : Type} (mix : Block → Block → Block) (encrypt : Block → Block) :
    Block → List Block → List Block
  | _, [] => []
  | before, block :: rest =>
    encrypt (mix block before) :: encryptChain mix encrypt (encrypt (mix block before)) rest

/-- `decrypt_chain`: every block is decrypted and mixed with the encrypted one before it. -/
def decryptChain {Block : Type} (mix : Block → Block → Block) (decrypt : Block → Block) :
    Block → List Block → List Block
  | _, [] => []
  | before, block :: rest => mix (decrypt block) before :: decryptChain mix decrypt block rest

/-- `cipher.rs`: what is encrypted in a chain is decrypted to the same blocks. -/
theorem encryption_chain_round_trip {Block : Type} (mix : Block → Block → Block)
    (encrypt decrypt : Block → Block) (h_mix : ∀ a b, mix (mix a b) b = a)
    (h_key : ∀ a, decrypt (encrypt a) = a) (start : Block) (blocks : List Block) :
    decryptChain mix decrypt start (encryptChain mix encrypt start blocks) = blocks := by
  induction blocks generalizing start with
  | nil => rfl
  | cons block rest ih => simp [encryptChain, decryptChain, h_mix, h_key, ih]

/-- `cipher.rs`: `mix` is the exclusive or of the bytes, which takes itself back. -/
theorem encryption_mix_takes_itself_back (a b : BitVec 8) : (a ^^^ b) ^^^ b = a := by
  simp [BitVec.xor_assoc]

/-- `cipher.rs`: blocks may be decrypted in groups, when a group goes on with the last encrypted
    block of the group before it. -/
theorem encryption_chain_in_groups {Block : Type} (mix : Block → Block → Block)
    (decrypt : Block → Block) (start : Block) (first rest : List Block) :
    decryptChain mix decrypt start (first ++ rest) =
      decryptChain mix decrypt start first ++
        decryptChain mix decrypt (first.foldl (fun _ block => block) start) rest := by
  induction first generalizing start with
  | nil => rfl
  | cons block first ih => simp [decryptChain, ih]

/-- `sized`: a value with another length. -/
def sized {α : Type} (value : List α) (length : Nat) (filler : α) : List α :=
  value.take length ++ List.replicate (length - value.length) filler

/-- `cipher.rs`: a value that is brought to a length has it, and begins as it did. -/
theorem encryption_sized_has_the_length {α : Type} (value : List α) (length : Nat) (filler : α) :
    (sized value length filler).length = length ∧
    (sized value length filler).take (min length value.length) = value.take length := by
  constructor
  · simp [sized]; omega
  · simp only [sized]
    rw [List.take_append_of_le_length (by simp), List.take_take, Nat.min_eq_left (Nat.min_le_left _ _)]
    by_cases h : length ≤ value.length
    · rw [Nat.min_eq_left h]
    · rw [Nat.min_eq_right (by omega), List.take_length, List.take_of_length_le (by omega)]

/-- The number of three bytes in `to_base64`. -/
def threeBytes (a b c : Nat) : Nat := (a * 256 + b) * 256 + c

/-- `agile.rs`: three bytes become four digits of six bits, which are the same bytes again. -/
theorem encryption_base64_round_trip (a b c : Nat) (ha : a < 256) (hb : b < 256) (hc : c < 256) :
    let number := threeBytes a b c
    let digits := [number / 262144 % 64, number / 4096 % 64, number / 64 % 64, number % 64]
    (∀ digit ∈ digits, digit < 64) ∧
    digits.foldl (fun value digit => value * 64 + digit) 0 = number ∧
    number / 65536 = a ∧ number / 256 % 256 = b ∧ number % 256 = c := by
  simp only [threeBytes, List.foldl, List.mem_cons, List.not_mem_nil, or_false]
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro digit h; omega
  all_goals omega

/-- `agile.rs`: a part of 4096 bytes has whole blocks of 16. -/
theorem encryption_segment_has_whole_blocks (segments : Nat) : segments * 4096 % 16 = 0 := by
  omega

end FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.CipherChain
