import Bracket.Defs

/-!
# What the four comparisons determine

The protocol sends four three-valued comparisons and nothing else. The claim
the design rests on is that they determine the relation: that the answer the
asker computes from them is the answer they would have computed with both
ranges in hand.

The Rust checks this by enumerating a domain. That is a proof for the axis it
enumerates. These are proofs for every pair of integer intervals, which is the
statement the code actually needs, since neither definition looks at the axis.
-/

namespace Bracket

/-! ## Reading the comparison as arithmetic

`omega` knows about `<` and `≤` and nothing about `Ordering`, so the first job
is to put these in its language. -/

@[simp] theorem cmp3_eq_lt {a b : Int} : cmp3 a b = .lt ↔ a < b := by
  constructor
  · intro h
    unfold cmp3 at h
    split at h
    · assumption
    · split at h <;> simp at h
  · intro h
    unfold cmp3
    rw [ite_eq_left h]

@[simp] theorem cmp3_eq_gt {a b : Int} : cmp3 a b = .gt ↔ b < a := by
  constructor
  · intro h
    unfold cmp3 at h
    split at h
    · simp at h
    · split at h
      · simp at h
      · omega
  · intro h
    unfold cmp3
    rw [ite_eq_right (by omega), ite_eq_right (by omega)]

@[simp] theorem cmp3_eq_eq {a b : Int} : cmp3 a b = .eq ↔ a = b := by
  constructor
  · intro h
    unfold cmp3 at h
    split at h
    · simp at h
    · split at h
      · assumption
      · simp at h
  · intro h
    subst h
    unfold cmp3
    rw [ite_eq_right (by omega), ite_eq_left rfl]

/-! ## The claim -/

/-- **The four comparisons determine the relation.**

For every pair of valid ranges, what the protocol derives from the four
comparisons is exactly what the reference computes from the endpoints.

If this failed, the protocol would be sending something that does not pin down
the answer, and the bit-decomposition that carries those four comparisons
would be the wrong size. -/
theorem relation_is_determined_by_the_comparisons (s t : Range) :
    (between s t).relation = relationTo s t := by
  unfold between Comparisons.relation relationTo
  simp only [cmp3_eq_lt, cmp3_eq_gt, ne_eq]
  split <;> rename_i h₁ <;> simp_all <;>
    split <;> rename_i h₂ <;> simp_all <;>
      split <;> rename_i h₃ <;> simp_all <;>
        split <;> rename_i h₄ <;> simp_all <;>
          split <;> simp_all <;> omega

/-! ## The other side of the same comparison -/

theorem flip_cmp3 (a b : Int) : Ordering.flip (cmp3 a b) = cmp3 b a := by
  rcases (by omega : a < b ∨ a = b ∨ b < a) with h | h | h
  · rw [cmp3_eq_lt.mpr h, cmp3_eq_gt.mpr h]; rfl
  · subst h; rw [cmp3_eq_eq.mpr rfl]; rfl
  · rw [cmp3_eq_gt.mpr h, cmp3_eq_lt.mpr h]; rfl

/-- **Flipping the comparisons is swapping the two sides.**

The asker holds one transcript and wants two readings of it: how the friend's
range sits relative to theirs, and how theirs sits relative to the friend's.
Flipping is sound because it produces exactly the transcript of the swapped
pair, so the second reading needs no second exchange. -/
theorem mirrored_is_the_other_side (s t : Range) :
    (between s t).mirrored = between t s := by
  unfold between Comparisons.mirrored
  simp only [flip_cmp3]

/-- What the answerer's own range would be called, read off the asker's
transcript. -/
theorem the_mirror_is_the_mirrored_relation (s t : Range) :
    (between s t).mirrored.relation = relationTo t s := by
  rw [mirrored_is_the_other_side, relation_is_determined_by_the_comparisons]

end Bracket
