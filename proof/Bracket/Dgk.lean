import Bracket.Comparator
import Bracket.Relation

/-!
# The comparator is the comparison

What the asker reads out of a reply is the ordering of the two endpoints.

The claim has three parts, and they are separate because they fail separately.
The equality ciphertext is zero exactly when the values match. Some `z_i` is
zero exactly when the asker's value is the larger. And at most one `z_i` is
ever zero, which is what makes the shuffle sufficient: a list with two zeros in
it would disclose a distance however well it was permuted.
-/

namespace Bracket

/-! ## Bits -/

theorem bit_le_one (v i : Nat) : bit v i ≤ 1 := by
  unfold bit; omega

theorem bit_cases (v i : Nat) : bit v i = 0 ∨ bit v i = 1 := by
  have := bit_le_one v i; omega

theorem trunc_lt (v n : Nat) : trunc v n < 2 ^ n :=
  Nat.mod_lt _ (Nat.two_pow_pos n)

theorem trunc_zero (v : Nat) : trunc v 0 = 0 := by
  unfold trunc; simp [Nat.mod_one]

/-- Peeling the top bit off a truncation. Everything about orderings of
truncations comes from this one identity. -/
theorem trunc_succ (v n : Nat) : trunc v (n + 1) = trunc v n + bit v n * 2 ^ n := by
  unfold trunc bit
  rw [Nat.pow_succ, Nat.mod_mul, Nat.mul_comm (2 ^ n) (v / 2 ^ n % 2)]

/-! ## One position -/

theorem xorAt_nonneg (x y i : Nat) : 0 ≤ xorAt x y i := by
  unfold xorAt
  have := bit_le_one x i
  split <;> omega

theorem xorAt_eq_zero_iff (x y i : Nat) : xorAt x y i = 0 ↔ bit x i = bit y i := by
  unfold xorAt
  have hx := bit_le_one x i
  have hy := bit_le_one y i
  split <;> omega

/-! ## Bits above a position -/

theorem above_nonneg (x y n i : Nat) : 0 ≤ above x y n i := by
  induction n with
  | zero => unfold above; omega
  | succ n ih =>
    unfold above
    have := xorAt_nonneg x y n
    split <;> omega

/-- The count is zero exactly when every bit above the position agrees, which
is what makes a zero `z_i` a statement about the *first* difference. -/
theorem above_eq_zero_iff (x y n i : Nat) :
    above x y n i = 0 ↔ ∀ j, i < j → j < n → bit x j = bit y j := by
  induction n with
  | zero => unfold above; simp
  | succ n ih =>
    unfold above
    have hterm : 0 ≤ (if i < n then xorAt x y n else 0) := by
      have := xorAt_nonneg x y n; split <;> omega
    have hrest := above_nonneg x y n i
    constructor
    · intro h j hij hjn
      have h1 : (if i < n then xorAt x y n else 0) = 0 := by omega
      have h2 : above x y n i = 0 := by omega
      rcases Nat.lt_or_ge j n with hj | hj
      · exact (ih.mp h2) j hij hj
      · have hjn' : j = n := by omega
        subst hjn'
        rw [ite_eq_left hij] at h1
        exact (xorAt_eq_zero_iff x y j).mp h1
    · intro h
      have h2 : above x y n i = 0 := ih.mpr (fun j hij hjn => h j hij (by omega))
      have h1 : (if i < n then xorAt x y n else 0) = 0 := by
        split
        · exact (xorAt_eq_zero_iff x y n).mpr (h n (by assumption) (by omega))
        · rfl
      omega

theorem above_le (x y n i : Nat) : above x y n i ≤ n := by
  induction n with
  | zero => unfold above; omega
  | succ n ih =>
    have hterm : (if i < n then xorAt x y n else 0) ≤ 1 := by
      unfold xorAt
      have := bit_le_one x n
      have := bit_le_one y n
      split
      · split <;> omega
      · omega
    have hcast : ((n + 1 : Nat) : Int) = 1 + (n : Int) := by omega
    unfold above
    rw [hcast]
    exact Int.add_le_add hterm ih

/-! ## When a position yields zero -/

/-- The characterisation the whole construction rests on: `z_i` is zero exactly
when `i` is the most significant differing position and the asker's bit is the
set one.

True for every multiplier at or above one. Nothing can cancel, because both
terms are non-negative whenever the asker's bits really are bits, which is what
the per-bit proofs establish. -/
theorem zWith_eq_zero_iff (sep x y n i : Nat) (hsep : 1 ≤ sep) :
    zWith sep x y n i = 0 ↔
      bit x i = 1 ∧ bit y i = 0 ∧ ∀ j, i < j → j < n → bit x j = bit y j := by
  unfold zWith
  have hx := bit_le_one x i
  have hy := bit_le_one y i
  have hge := above_nonneg x y n i
  have hs : (1 : Int) ≤ (sep : Int) := by exact_mod_cast hsep
  rcases Nat.lt_or_ge 0 (above x y n i).natAbs with hpos | hzero
  · -- Below the first difference the multiplier keeps `z_i` clear of zero.
    have h1 : 1 ≤ above x y n i := by omega
    have hmul : (1 : Int) * 1 ≤ (sep : Int) * above x y n i :=
      Int.mul_le_mul hs h1 (by omega) (by omega)
    constructor
    · intro h; omega
    · intro ⟨_, _, hall⟩
      have : above x y n i = 0 := (above_eq_zero_iff x y n i).mpr hall
      omega
  · have h0 : above x y n i = 0 := by omega
    rw [h0, Int.mul_zero]
    have hall := (above_eq_zero_iff x y n i).mp h0
    constructor
    · intro h; exact ⟨by omega, by omega, hall⟩
    · intro ⟨h1, h2, _⟩; omega

theorem z_eq_zero_iff (x y n i : Nat) :
    z x y n i = 0 ↔
      bit x i = 1 ∧ bit y i = 0 ∧ ∀ j, i < j → j < n → bit x j = bit y j :=
  zWith_eq_zero_iff separation x y n i (by unfold separation; omega)

/-- At most one position is ever zero. The reply is a list of ciphertexts, so
two zeros would be a second fact about the values, and no permutation of the
list would hide it. -/
theorem at_most_one_zero (x y n i j : Nat) (hi : z x y n i = 0) (hj : z x y n j = 0)
    (hin : i < n) (hjn : j < n) : i = j := by
  obtain ⟨hxi, hyi, halli⟩ := (z_eq_zero_iff x y n i).mp hi
  obtain ⟨hxj, hyj, hallj⟩ := (z_eq_zero_iff x y n j).mp hj
  rcases Nat.lt_trichotomy i j with h | h | h
  · have := halli j h hjn; omega
  · exact h
  · have := hallj i h hin; omega

/-- The arithmetic stays small, which is what lets the model work over the
integers while the code works in a prime-order group. The multiplier and the
bit count together bound it, and that bound, not the multiplier's value, is
what has to stay below the group order. -/
theorem zWith_bounded (sep x y n i : Nat) :
    0 ≤ zWith sep x y n i ∧ zWith sep x y n i ≤ sep * n + 2 := by
  unfold zWith
  have h0 := above_nonneg x y n i
  have hle := above_le x y n i
  have hx := bit_le_one x i
  have hy := bit_le_one y i
  have hmul : (sep : Int) * above x y n i ≤ (sep : Int) * (n : Int) :=
    Int.mul_le_mul_of_nonneg_left hle (by omega)
  have hnn : 0 ≤ (sep : Int) * above x y n i := Int.mul_nonneg (by omega) h0
  omega

theorem z_bounded (x y n i : Nat) :
    0 ≤ z x y n i ∧ z x y n i ≤ separation * n + 2 :=
  zWith_bounded separation x y n i

/-! ## Reading the list -/

theorem anyZero_iff (x y n : Nat) :
    ∀ k, anyZero x y n k = true ↔ ∃ i, i < k ∧ z x y n i = 0 := by
  intro k
  induction k with
  | zero => unfold anyZero; simp
  | succ k ih =>
    unfold anyZero
    simp only [Bool.or_eq_true, beq_iff_eq, ih]
    constructor
    · rintro (h | ⟨i, hi, hz⟩)
      · exact ⟨k, by omega, h⟩
      · exact ⟨i, by omega, hz⟩
    · rintro ⟨i, hi, hz⟩
      rcases Nat.lt_or_ge i k with h | h
      · exact Or.inr ⟨i, h, hz⟩
      · have : i = k := by omega
        subst this
        exact Or.inl hz

/-! ## Greater-than -/

/-- Comparing by the most significant differing bit is comparing the values.

This is the step the paper construction takes as read, and it is the one that
decides whether the list of `z_i` means anything. -/
theorem trunc_lt_trunc_iff (x y : Nat) :
    ∀ n, trunc y n < trunc x n ↔
      ∃ i, i < n ∧ bit x i = 1 ∧ bit y i = 0 ∧ ∀ j, i < j → j < n → bit x j = bit y j := by
  intro n
  induction n with
  | zero =>
    rw [trunc_zero, trunc_zero]
    constructor
    · intro h; omega
    · rintro ⟨i, hi, -⟩; omega
  | succ n ih =>
    rw [trunc_succ, trunc_succ]
    have hxn := trunc_lt x n
    have hyn := trunc_lt y n
    rcases bit_cases x n with hx | hx <;> rcases bit_cases y n with hy | hy
    · -- Both clear: the top bit says nothing, so recurse.
      rw [hx, hy]
      simp only [Nat.zero_mul, Nat.add_zero, ih]
      constructor
      · rintro ⟨i, hi, h1, h2, h3⟩
        refine ⟨i, by omega, h1, h2, ?_⟩
        intro j hij hjn
        rcases Nat.lt_or_ge j n with h | h
        · exact h3 j hij h
        · have : j = n := by omega
          subst this; omega
      · rintro ⟨i, hi, h1, h2, h3⟩
        have hine : i ≠ n := by intro h; subst h; omega
        exact ⟨i, by omega, h1, h2, fun j hij hjn => h3 j hij (by omega)⟩
    · -- The asker's bit is clear and the answerer's set: the asker is smaller.
      rw [hx, hy]
      constructor
      · intro h; omega
      · rintro ⟨i, hi, h1, h2, h3⟩
        rcases Nat.lt_or_ge i n with h | h
        · have := h3 n h (by omega); omega
        · have : i = n := by omega
          subst this; omega
    · -- The asker's bit is set and the answerer's clear: the asker is larger.
      rw [hx, hy]
      refine ⟨fun _ => ⟨n, by omega, hx, hy, fun j hj1 hj2 => by omega⟩, fun _ => by omega⟩
    · -- Both set: recurse again.
      rw [hx, hy]
      have hred : trunc y n + 1 * 2 ^ n < trunc x n + 1 * 2 ^ n ↔ trunc y n < trunc x n := by
        omega
      rw [hred, ih]
      constructor
      · rintro ⟨i, hi, h1, h2, h3⟩
        refine ⟨i, by omega, h1, h2, ?_⟩
        intro j hij hjn
        rcases Nat.lt_or_ge j n with h | h
        · exact h3 j hij h
        · have : j = n := by omega
          subst this; omega
      · rintro ⟨i, hi, h1, h2, h3⟩
        have hine : i ≠ n := by intro h; subst h; omega
        exact ⟨i, by omega, h1, h2, fun j hij hjn => h3 j hij (by omega)⟩

theorem anyZero_iff_gt (x y n : Nat) :
    anyZero x y n n = true ↔ trunc y n < trunc x n := by
  rw [anyZero_iff, trunc_lt_trunc_iff]
  constructor
  · rintro ⟨i, hi, hz⟩
    obtain ⟨h1, h2, h3⟩ := (z_eq_zero_iff x y n i).mp hz
    exact ⟨i, hi, h1, h2, h3⟩
  · rintro ⟨i, hi, h1, h2, h3⟩
    exact ⟨i, hi, (z_eq_zero_iff x y n i).mpr ⟨h1, h2, h3⟩⟩

/-! ## Equality -/

theorem reassemble_eq_trunc (x : Nat) : ∀ n, reassemble x n = trunc x n := by
  intro n
  induction n with
  | zero => unfold reassemble; rw [trunc_zero]
  | succ n ih => unfold reassemble; rw [ih, trunc_succ]

/-! ## The claim -/

/-- **What the asker reads out is the ordering of the endpoints.**

Stated about the low `n` bits, because that is all the protocol transmits. The
answerer's value enters the equality ciphertext untruncated, so it has to fit:
`hy` is that requirement, and it is the coupling between the bit width and the
endpoint type. -/
theorem resolve_is_the_comparison (x y n : Nat) (hy : y < 2 ^ n) :
    resolve x y n = cmp3 (trunc x n : Int) (y : Int) := by
  have hyt : trunc y n = y := Nat.mod_eq_of_lt hy
  have hxt := trunc_lt x n
  unfold resolve
  rw [reassemble_eq_trunc]
  by_cases heq : ((trunc x n : Int) - (y : Int) = 0)
  · rw [ite_eq_left heq]
    exact (cmp3_eq_eq.mpr (by omega)).symm
  · rw [ite_eq_right heq]
    by_cases hb : anyZero x y n n = true
    · rw [ite_eq_left hb]
      have hgt := (anyZero_iff_gt x y n).mp hb
      rw [hyt] at hgt
      exact (cmp3_eq_gt.mpr (by exact_mod_cast hgt)).symm
    · rw [ite_eq_right hb]
      have hnot : ¬(trunc y n < trunc x n) := fun hc => hb ((anyZero_iff_gt x y n).mpr hc)
      rw [hyt] at hnot
      exact (cmp3_eq_lt.mpr (by omega)).symm

/-- The form the protocol uses: both endpoints fit in the transmitted width, so
the comparison is of the values themselves. -/
theorem resolve_is_the_comparison_of_values (x y n : Nat) (hx : x < 2 ^ n) (hy : y < 2 ^ n) :
    resolve x y n = cmp3 (x : Int) (y : Int) := by
  rw [resolve_is_the_comparison x y n hy]
  have : trunc x n = x := Nat.mod_eq_of_lt hx
  rw [this]

end Bracket
