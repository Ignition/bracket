# The protocol, checked by machine

Three claims hold the design up, and the Rust checks them by enumerating the
axis it happens to be configured for. That is a proof for 254 bands and eight
bits. This is a proof for every integer interval and every bit width, which is
the statement the code actually needs, because neither the relation nor the
comparator looks at the axis.

Lean 4, no Mathlib. Everything here is linear integer arithmetic and case
analysis, which `omega` handles from core, so the whole development builds in
about a second and runs on every push rather than needing a cached copy of
somebody else's library.

```bash
bash scripts/check-proof.sh    # build, then audit what the proofs rest on
```

## What is proved

| Claim | Theorem |
| --- | --- |
| The four comparisons determine the relation | `relation_is_determined_by_the_comparisons` |
| Flipping the comparisons is swapping the two sides | `mirrored_is_the_other_side` |
| `z_i` is zero exactly at the most significant differing bit, when the asker's is the set one | `zWith_eq_zero_iff` |
| At most one `z_i` is ever zero | `at_most_one_zero` |
| Some `z_i` is zero exactly when the asker's value is the larger | `anyZero_iff_gt` |
| The equality ciphertext is zero exactly when the values match | `reassemble_eq_trunc` |
| What the asker reads out is the ordering | `resolve_is_the_comparison` |
| The arithmetic never approaches the group order | `zWith_bounded` |

Two of these say more than the code claims.

`relation_is_determined_by_the_comparisons` needs no assumption that a range is
the right way round. Lean's unused-variable linter said so: `lo ≤ hi` is never
reached for in the proof. The relation is ordinal, so it is determined by how
four numbers sort whether or not they form valid intervals.

`zWith_eq_zero_iff` holds for every multiplier at or above one, so the Rust's
`SEPARATION = 3` is not what makes the construction work. Both terms of
`s e_i + 1 - d_i` are non-negative once the asker's bits really are bits, and
nothing non-negative cancels. What does have to hold is `zWith_bounded`: the
largest value any `z_i` can take must stay below the group order, which at
eight bits is twenty-six against roughly 2^252.

## What is not proved

The model is the integer arithmetic the ciphertexts carry. Everything that
makes those integers secret sits outside it.

- **Nothing about the encryption.** The model assumes lifted ElGamal is
  additively homomorphic and that asking whether a ciphertext decrypts to zero
  answers exactly whether the plaintext is zero. Neither that nor the hardness
  it rests on is formalised here.
- **Nothing about the bit proofs.** `zWith_eq_zero_iff` assumes every
  transmitted bit is zero or one. The Chaum-Pedersen proofs are what enforce
  that, and their soundness, along with the Fiat-Shamir transform that makes
  them non-interactive, is not formalised. The assumption is at least explicit:
  if a bit could carry an arbitrary scalar, the theorem's hypothesis fails and
  so does the conclusion.
- **Nothing about blinding or shuffling.** That multiplying by a random
  non-zero scalar preserves zero-ness and destroys everything else is assumed.
  `at_most_one_zero` establishes what the shuffle has to hide, which is a
  position and not a count; it does not establish that the shuffle hides it.
- **Nothing connects Lean to Rust.** The definitions are a transcription,
  checked by reading them side by side. Change `comparison.rs` and nothing here
  objects. Treat the correspondence as a comment that happens to compile.
- **Nothing about the rest of the program**: the wire format, the envelope, the
  passphrase vault, the axis, the page.
- **Nothing about how much an answer discloses.** The leakage figures in the
  top-level README are counting arguments made by hand.

## Layout

Statements are separated from the arithmetic they need, so editing a proof does
not rebuild what depends on it, and so the shape of the argument is readable
without the tactics.

- `Bracket/Defs.lean`: the relation and the four comparisons, over the integers.
- `Bracket/Relation.lean`: that the comparisons determine the relation, and that
  flipping them swaps the sides.
- `Bracket/Comparator.lean`: the bit-level protocol, as the arithmetic the
  answerer performs on plaintexts it cannot see.
- `Bracket/Dgk.lean`: that reading the reply gives the ordering.
