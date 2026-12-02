//! Three-valued comparison of an encrypted endpoint against a plaintext one.
//!
//! The asker sends an endpoint bit by bit, encrypted. The answerer knows its
//! own endpoint in the clear and must produce something from which the asker
//! learns the ordering and nothing else: not the distance, and not which bit
//! position the two values first differ at, since that is itself a statement
//! about distance.
//!
//! Greater-than uses the Damgard-Geisler-Kroigaard construction. For each bit
//! position `i`, counting `e_i` differing bits strictly above it and taking
//! `d_i` as the difference of the bits at it,
//!
//! ```text
//! z_i = 3 e_i + 1 - d_i
//! ```
//!
//! is zero exactly when `i` is the most significant differing position and the
//! asker's bit is the one set. So some `z_i` is zero if and only if the asker's
//! value is the larger, and at most one ever is. Above the first difference
//! `z_i` is one; below it `e_i` is at least one and the multiplier keeps `z_i`
//! clear of zero.
//!
//! Equality is cheaper and separate: reassembling the value from its encrypted
//! bits and subtracting the known one gives a ciphertext that is zero exactly
//! when they match.
//!
//! Every returned ciphertext is multiplied by an independent random scalar,
//! which preserves whether it is zero and destroys everything else, and the
//! greater-than ciphertexts are shuffled so their order says nothing.

use core::cmp::Ordering;

use curve25519_dalek::scalar::Scalar;
use rand_core::{CryptoRng, RngCore};

use crate::budget::{CIPHERTEXT_LEN, ENDPOINT_BITS};
use crate::elgamal::{Ciphertext, PublicKey, SecretKey};

use crate::EncryptedBit;

/// Keeps `z_i` away from zero below the first differing bit.
///
/// Any multiplier of one or more does that, because `e_i` and `1 - d_i` are
/// both non-negative once every transmitted bit really is a bit, and nothing
/// non-negative cancels. The per-bit proofs are what make that hold, so this
/// constant is margin rather than mechanism: it is the bit proofs failing, not
/// a smaller multiplier, that would let a `z_i` reach zero early.
///
/// What does have to hold is that `SEPARATION * ENDPOINT_BITS + 2` stays below
/// the group order, so the sum never wraps. At eight bits that is twenty-six.
const SEPARATION: u8 = 3;

/// One endpoint, bit by bit, each bit carrying its own well-formedness proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedEndpoint {
    /// Least significant first, always `ENDPOINT_BITS` of them: both the
    /// constructor and the parser fix the count, and the comparison walks
    /// this vector rather than a separate bound.
    bits: Vec<EncryptedBit>,
}

impl EncryptedEndpoint {
    pub fn new<R: RngCore + CryptoRng>(public: PublicKey, value: u8, rng: &mut R) -> Self {
        let bits = (0..ENDPOINT_BITS)
            .map(|index| {
                let bit = (value >> index) & 1 == 1;
                EncryptedBit::new(public, bit, rng)
            })
            .collect();
        Self { bits }
    }

    /// Every bit must prove it is a bit. Without this the asker could store a
    /// value where a bit belongs and read the answerer's endpoint out of the
    /// reply.
    #[must_use]
    pub fn verify(&self, public: PublicKey) -> bool {
        self.bits.len() == ENDPOINT_BITS && self.bits.iter().all(|bit| bit.verify(public))
    }

    pub fn byte_len() -> usize {
        (crate::budget::CIPHERTEXT_LEN + crate::budget::BIT_PROOF_LEN) * ENDPOINT_BITS
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.bits.iter().flat_map(|bit| bit.to_bytes()).collect()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let stride = crate::budget::CIPHERTEXT_LEN + crate::budget::BIT_PROOF_LEN;
        if bytes.len() != stride * ENDPOINT_BITS {
            return None;
        }
        let bits = bytes
            .chunks(stride)
            .map(EncryptedBit::from_bytes)
            .collect::<Option<Vec<_>>>()?;
        Some(Self { bits })
    }

    /// `x_j XOR y_j` as a ciphertext. When the answerer's bit is set the XOR is
    /// the complement, which is one minus the encrypted bit.
    fn xor_with(&self, position: usize, theirs: u8) -> Ciphertext {
        let bit = *self.bits[position].ciphertext();
        if (theirs >> position) & 1 == 1 {
            Ciphertext::encrypting_constant(1) - bit
        } else {
            bit
        }
    }
}

/// The answerer's reply to one comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlindedComparison {
    /// One per bit position, shuffled. At most one is zero, and one is zero
    /// exactly when the asker's value is the greater.
    greater: Vec<Ciphertext>,
    /// Zero exactly when the two values are equal.
    equal: Ciphertext,
}

impl BlindedComparison {
    /// Needs no public key: a known constant is a valid ciphertext under every
    /// key, having no randomness, so every operation here is on ciphertexts the
    /// asker already produced.
    pub fn compute<R: RngCore + CryptoRng>(
        mine: &EncryptedEndpoint,
        theirs: u8,
        rng: &mut R,
    ) -> Self {
        let differing: Vec<Ciphertext> = (0..ENDPOINT_BITS)
            .map(|position| mine.xor_with(position, theirs))
            .collect();

        let mut greater = Vec::with_capacity(ENDPOINT_BITS);
        for (position, bit) in mine.bits.iter().enumerate() {
            // Differing bits strictly above this one.
            let above = differing[(position + 1)..]
                .iter()
                .fold(Ciphertext::encrypting_constant(0), |sum, term| sum + *term);

            let their_bit = (theirs >> position) & 1;
            // 3 e_i + 1 - d_i, where d_i = x_i - y_i.
            let mut term = above * Scalar::from(SEPARATION)
                + Ciphertext::encrypting_constant(1 + their_bit)
                - *bit.ciphertext();
            term = term * nonzero_scalar(rng);
            greater.push(term);
        }
        shuffle(&mut greater, rng);

        // Reassemble the value from its bits, subtract the known one.
        let reassembled = (0..ENDPOINT_BITS)
            .map(|position| *mine.bits[position].ciphertext() * Scalar::from(1u64 << position))
            .fold(Ciphertext::encrypting_constant(0), |sum, term| sum + term);
        let equal = (reassembled - Ciphertext::encrypting_constant(theirs)) * nonzero_scalar(rng);

        Self { greater, equal }
    }

    pub fn byte_len() -> usize {
        CIPHERTEXT_LEN * (ENDPOINT_BITS + 1)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.greater
            .iter()
            .chain(core::iter::once(&self.equal))
            .flat_map(|ciphertext| ciphertext.to_bytes())
            .collect()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != CIPHERTEXT_LEN * (ENDPOINT_BITS + 1) {
            return None;
        }
        let mut parts = bytes
            .chunks(CIPHERTEXT_LEN)
            .map(Ciphertext::from_bytes)
            .collect::<Option<Vec<_>>>()?;
        let equal = parts.pop()?;
        Some(Self {
            greater: parts,
            equal,
        })
    }
}

fn nonzero_scalar<R: RngCore + CryptoRng>(rng: &mut R) -> Scalar {
    loop {
        let scalar = Scalar::random(rng);
        if scalar != Scalar::ZERO {
            return scalar;
        }
    }
}

/// Fisher-Yates. The order of the greater-than ciphertexts would otherwise
/// reveal the most significant differing bit position, which is a statement
/// about how far apart the two values are.
/// A uniform index below `bound`, by rejection rather than by remainder.
///
/// `next_u32() % bound` is biased whenever `bound` does not divide 2^32, which
/// is most of the bounds a Fisher-Yates pass uses. The bias here would be
/// around one part in a billion, so this is not what hides anything today; it
/// is that the permutation is the only thing standing between the asker and
/// the position of the most significant differing bit, and a biased
/// permutation is a weaker thing to rest that on than a uniform one. Rejection
/// costs an occasional extra draw and nothing else.
fn index_below<R: RngCore + CryptoRng>(bound: usize, rng: &mut R) -> usize {
    debug_assert!(bound > 0);
    let bound = bound as u32;
    // The largest multiple of `bound` that fits in u32. Draws at or above it
    // are the ones that would skew the result, so they are discarded.
    let limit = u32::MAX - (u32::MAX % bound);
    loop {
        let draw = rng.next_u32();
        if draw < limit {
            return (draw % bound) as usize;
        }
    }
}

fn shuffle<T, R: RngCore + CryptoRng>(items: &mut [T], rng: &mut R) {
    for index in (1..items.len()).rev() {
        items.swap(index, index_below(index + 1, rng));
    }
}

impl SecretKey {
    /// Reads the ordering out of a reply, learning nothing else.
    pub fn resolve(&self, answer: &BlindedComparison) -> Ordering {
        if self.decrypts_to_zero(&answer.equal) {
            return Ordering::Equal;
        }
        if answer
            .greater
            .iter()
            .any(|candidate| self.decrypts_to_zero(candidate))
        {
            return Ordering::Greater;
        }
        Ordering::Less
    }
}
