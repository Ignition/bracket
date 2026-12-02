/-!
# The model

A transcription of what `crates/core/src/lib.rs` computes, over the integers
rather than over a fixed axis.

The protocol compares two closed intervals and discloses only how they sit
relative to one another. Both of the definitions below exist in the Rust: one
is the reference, read straight off the endpoints, and the other is what the
protocol can actually produce, which is a function of four three-valued
comparisons and nothing else. The whole design rests on those two agreeing.

Nothing here mentions a band count or a pay range, because neither definition
does. They are ordinal: they turn on how four numbers sort. Proving them over
all integers is therefore a stronger statement than checking them over an
axis, and a shorter one.
-/

namespace Bracket

/-- A closed interval. `Valid` is carried separately so the arithmetic stays
in view rather than being hidden inside a subtype. -/
structure Range where
  lo : Int
  hi : Int
  deriving DecidableEq, Repr

/-- The only assumption the protocol makes about a range. -/
def Range.Valid (r : Range) : Prop := r.lo ≤ r.hi

/-- How the answerer's range sits relative to the asker's. Six outcomes, which
is what bounds how much one answer discloses. -/
inductive Relation where
  | above
  | below
  | brackets
  | inside
  | coversUpper
  | coversLower
  deriving DecidableEq, Repr

/-- The reference: decided directly from the endpoints.

Mirrors `Range::relation_to`. The inclusive comparisons in the `brackets` case
are deliberate, so that two identical ranges land there rather than in a
category of their own. -/
def relationTo (s t : Range) : Relation :=
  if t.lo > s.hi then .above
  else if t.hi < s.lo then .below
  else if t.lo ≤ s.lo ∧ t.hi ≥ s.hi then .brackets
  else if t.lo ≥ s.lo ∧ t.hi ≤ s.hi then .inside
  else if t.hi > s.hi then .coversUpper
  else .coversLower

/-- A three-way comparison. Written out rather than taken from `Ord`, so that
the lemmas relating it to `<` and `≤` are ours and `omega` can see through
them. -/
def cmp3 (a b : Int) : Ordering :=
  if a < b then .lt else if a = b then .eq else .gt

/-- The four comparisons the protocol transmits: each of the asker's endpoints
against each of the answerer's. Nothing else about the ranges crosses the
wire. -/
structure Comparisons where
  loLo : Ordering
  loHi : Ordering
  hiLo : Ordering
  hiHi : Ordering
  deriving DecidableEq, Repr

/-- What the asker can compute from an honest reply. -/
def between (s t : Range) : Comparisons where
  loLo := cmp3 s.lo t.lo
  loHi := cmp3 s.lo t.hi
  hiLo := cmp3 s.hi t.lo
  hiHi := cmp3 s.hi t.hi

/-- The relation as the protocol derives it, from the four comparisons alone.

Mirrors `Comparisons::relation`. This is the function that has to agree with
`relationTo`: if it did not, the protocol would be transmitting something that
does not determine the answer. -/
def Comparisons.relation (c : Comparisons) : Relation :=
  if c.hiLo = .lt then .above
  else if c.loHi = .gt then .below
  else if c.loLo ≠ .lt ∧ c.hiHi ≠ .gt then .brackets
  else if c.loLo ≠ .gt ∧ c.hiHi ≠ .lt then .inside
  else if c.hiHi = .lt then .coversUpper
  else .coversLower

/-- Swapping the two sides of every comparison, which is how the asker works
out what the answerer would see. Mirrors `Comparisons::mirrored`. -/
def Ordering.flip : Ordering → Ordering
  | .lt => .gt
  | .eq => .eq
  | .gt => .lt

def Comparisons.mirrored (c : Comparisons) : Comparisons where
  loLo := Ordering.flip c.loLo
  loHi := Ordering.flip c.hiLo
  hiLo := Ordering.flip c.loHi
  hiHi := Ordering.flip c.hiHi

end Bracket
