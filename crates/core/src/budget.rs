//! Payload size budget, derived rather than quoted.
//!
//! The transport is links pasted into chat apps, so size is a constraint the
//! protocol has to be designed against rather than measured afterwards. These
//! constants state the intended sizes; the crypto must match them, and the test
//! suite fails if it stops doing so.

use crate::party::MAX_NAME_BYTES;
use crate::BANDS;

/// Bits needed for one band index.
///
/// Endpoints travel as `band - 1`, so the range to cover is `0..BANDS`. Rounded
/// up, because `ilog2` alone would undersize every band count that is not a
/// power of two: forty-eight bands would get five bits and encode thirty-two.
pub const ENDPOINT_BITS: usize = (BANDS - 1).ilog2() as usize + 1;

/// Both endpoints travel bit-decomposed. The verifier derives all eight
/// predicates (four greater-than, four equality) from these plus its own
/// plaintext endpoints, which is why the count is two endpoints rather than
/// four comparisons.
pub const ENCRYPTED_BITS: usize = 2 * ENDPOINT_BITS;

/// A lifted-ElGamal ciphertext: two compressed Curve25519 points.
pub const CIPHERTEXT_LEN: usize = 64;

/// A Chaum-Pedersen disjunctive proof that a ciphertext holds zero or one:
/// a challenge and a response per branch, and nothing else. The commitments
/// are not sent, because a verifier derives them from exactly these and would
/// have done so anyway.
///
/// Mandatory, not optional. Without it the sender can store the index as the
/// value instead of a monotone bit, and a single oblivious selection returns
/// the recipient's exact endpoint rather than one bit.
///
/// Both branches are transmitted in full, including the fabricated one, which
/// is what hides which branch the prover could actually answer. That is why the
/// proof costs more than the ciphertext it describes.
pub const BIT_PROOF_LEN: usize = 4 * 32;

/// A compressed Curve25519 point.
pub const EPHEMERAL_KEY_LEN: usize = 32;

/// The asker's public key, then both endpoints bit by bit with a proof each.
pub const INVITE_BODY_LEN: usize =
    EPHEMERAL_KEY_LEN + ENCRYPTED_BITS * (CIPHERTEXT_LEN + BIT_PROOF_LEN);

/// Four comparisons. Each is one shuffled greater-than ciphertext per bit
/// position plus one for equality.
pub const RESPONSE_BODY_LEN: usize = 4 * (ENDPOINT_BITS + 1) * CIPHERTEXT_LEN;

/// One length-prefixed name.
pub const NAME_FIELD_LEN: usize = 1 + MAX_NAME_BYTES;

/// Which currency the figures are read in. One byte, and presentational: the
/// comparison is on band indices either way.
pub const CURRENCY_LEN: usize = 1;

/// An invite names the asker and the recipient, and says which currency the
/// axis is being read in.
pub const MAX_INVITE_BODY_LEN: usize = INVITE_BODY_LEN + CURRENCY_LEN + 2 * NAME_FIELD_LEN;

/// A reply names the responder.
pub const MAX_RESPONSE_BODY_LEN: usize = RESPONSE_BODY_LEN + NAME_FIELD_LEN;

/// What a link may cost in characters.
///
/// Not the 2,000 that is safe in every browser ever shipped: well-formedness
/// proofs put the invite past that, and they cannot be dropped without giving
/// up the ability for a friend to run his own copy of the app. This is the
/// limit modern browsers honour. Whether chat apps and mail clients honour it
/// is an outstanding measurement, and if they do not, the fallback is eight
/// bands rather than weaker proofs.
pub const LINK_BUDGET_CHARS: usize = 8_000;
