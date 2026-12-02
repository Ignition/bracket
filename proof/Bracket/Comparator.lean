/-!
# The bit-level comparator

A transcription of `crates/core/src/comparison.rs`.

The asker sends one endpoint as encrypted bits. The answerer holds its own
endpoint in the clear and, without decrypting anything, builds ciphertexts
from which the asker can read the ordering. The encryption is additively
homomorphic and the asker's only reading operation asks whether a ciphertext
decrypts to zero, so what the answerer is really computing is integer
arithmetic on plaintexts it cannot see. That arithmetic is what is modelled
here: everything below is the number carried in the exponent.

Modelling it this way assumes the arithmetic does not wrap the group order.
`z_bounded` discharges that, and it is the one place the model has to say
something about the curve rather than about the integers.
-/

namespace Bracket

/-- The number of bits in an endpoint. Mirrors `ENDPOINT_BITS`. -/
def width : Nat := 8

/-- Bit `i` of a value, least significant first. `(v >>> i) & 1` in the Rust;
written as division so the arithmetic lemmas are reachable. -/
def bit (v i : Nat) : Nat := v / 2 ^ i % 2

/-- The value a `width`-bit endpoint actually carries: the low `n` bits. The
protocol only ever transmits this much, so every claim is about it rather than
about the whole of `v`. -/
def trunc (v n : Nat) : Nat := v % 2 ^ n

/-- `x_i XOR y_i`, as the answerer computes it: its own bit is in the clear, so
a set bit turns the asker's ciphertext into its complement. Mirrors
`EncryptedEndpoint::xor_with`. -/
def xorAt (x y i : Nat) : Int :=
  if bit y i = 1 then 1 - (bit x i : Int) else (bit x i : Int)

/-- Differing bits strictly above `i`, counting only positions below `n`.
Mirrors the fold over `differing[(position + 1)..]`. -/
def above (x y : Nat) : Nat → Nat → Int
  | 0, _ => 0
  | n + 1, i => (if i < n then xorAt x y n else 0) + above x y n i

/-- The multiplier the Rust calls `SEPARATION`. -/
def separation : Nat := 3

/-- `z_i = s e_i + 1 - d_i`, with `d_i = x_i - y_i`.

The multiplier is a parameter because the code's choice of three is worth
testing rather than assuming: `zWith_eq_zero_iff` holds for every `s` at or
above one, so the value is not what makes the construction work.

The Rust adds the constant `1 + y_i` and subtracts the ciphertext of `x_i`,
which is the same thing, because `y_i` is a plaintext the answerer knows. -/
def zWith (sep x y n i : Nat) : Int :=
  (sep : Int) * above x y n i + (1 + (bit y i : Int)) - (bit x i : Int)

/-- What the code computes. -/
def z (x y n i : Nat) : Int := zWith separation x y n i

/-- Whether any position yields a zero. The Rust shuffles the ciphertexts and
then asks `any`, and a shuffle does not change whether any of them is zero, so
the model drops it. What the shuffle protects is covered by `at_most_one_zero`:
the asker could otherwise read a position off the list. -/
def anyZero (x y n : Nat) : Nat → Bool
  | 0 => false
  | k + 1 => (z x y n k == 0) || anyZero x y n k

/-- The value reassembled from its encrypted bits, which is what the equality
ciphertext is built from. Mirrors the `1 << position` fold. -/
def reassemble (x : Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => reassemble x n + bit x n * 2 ^ n

/-- What the asker reads out of a reply. Mirrors `SecretKey::resolve`: the
equality ciphertext first, then the greater-than list, then neither. -/
def resolve (x y n : Nat) : Ordering :=
  if (reassemble x n : Int) - y = 0 then .eq
  else if anyZero x y n n then .gt
  else .lt

end Bracket
