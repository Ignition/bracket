//! Proof that an ElGamal ciphertext encrypts zero or one, and nothing else.
//!
//! Without this the protocol collapses. The recipient of an encrypted range
//! obliviously selects from it, and if the sender were free to put arbitrary
//! values where the bits should be, a single selection would come back carrying
//! the recipient's own endpoint instead of one bit of answer. The ability for a
//! friend to run his own copy of the app is what makes the attack available:
//! the payload format is public and portable, so no one can be assumed to have
//! produced a payload with honest code.
//!
//! The construction is a Chaum-Pedersen proof of equal discrete logs, composed
//! disjunctively in the usual way (Cramer, Damgard and Schoenmakers): the
//! prover answers the branch it can and fabricates the other backwards from a
//! chosen challenge, with the two challenges constrained to sum to a hash of
//! the whole transcript. Made non-interactive by Fiat-Shamir.

use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use rand_core::{CryptoRng, RngCore};
use sha2::{Digest, Sha512};

use crate::budget::{BIT_PROOF_LEN, CIPHERTEXT_LEN};
use crate::elgamal::{Ciphertext, PublicKey};

/// Separates this proof's challenges from any other Fiat-Shamir transcript in
/// the protocol, so a proof cannot be lifted from one context into another.
const TRANSCRIPT_LABEL: &[u8] = b"bracket/bit-proof/v1";

/// Four scalars: a challenge and a response for each branch.
///
/// The commitments are not among them. A verifier derives each one from the
/// challenge and response it was given, which is what it did anyway before
/// comparing it against a transmitted copy, so transmitting the copy bought
/// nothing and cost four curve points a bit. What is checked instead is that
/// the two challenges sum to the hash of the commitments they imply, which is
/// the same statement and the same hardness: a prover with no witness would
/// have to choose challenges and responses whose own hash comes out right.
///
/// It also leaves a cheat less room than before. Commitments that disagreed
/// with the responses could be sent and had to be caught; now they cannot be
/// expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BitProof {
    /// One challenge per branch. They have to sum to the transcript hash,
    /// which is what stops the prover choosing both freely.
    e: [Scalar; 2],
    z: [Scalar; 2],
}

/// A single encrypted bit together with its proof of well-formedness. The two
/// are kept inseparable so no code path can use the ciphertext without having
/// had the opportunity to check it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncryptedBit {
    ciphertext: Ciphertext,
    proof: BitProof,
}

/// Branch `i` claims the ciphertext encrypts `i`, which means `c1 = r G` and
/// `c2 - i G = r pk` share the exponent `r`. This is the second of those two
/// targets.
fn branch_target(ciphertext: &Ciphertext, branch: usize) -> RistrettoPoint {
    ciphertext.c2 - RistrettoPoint::mul_base(&Scalar::from(branch as u64))
}

fn challenge(
    public: PublicKey,
    ciphertext: &Ciphertext,
    a: &[RistrettoPoint; 2],
    b: &[RistrettoPoint; 2],
) -> Scalar {
    let mut hasher = Sha512::new();
    hasher.update(TRANSCRIPT_LABEL);
    hasher.update(public.point().compress().as_bytes());
    hasher.update(ciphertext.c1.compress().as_bytes());
    hasher.update(ciphertext.c2.compress().as_bytes());
    for point in a.iter().chain(b.iter()) {
        hasher.update(point.compress().as_bytes());
    }
    Scalar::from_hash(hasher)
}

impl EncryptedBit {
    pub fn new<R: RngCore + CryptoRng>(public: PublicKey, bit: bool, rng: &mut R) -> Self {
        let mask = Scalar::random(rng);
        let ciphertext = public.encrypt_with(bit as u8, mask);

        let real = usize::from(bit);
        let fake = 1 - real;

        // The branch the prover cannot answer is built backwards from a
        // challenge and response it picks freely, which is why it looks valid
        // without a witness.
        let e_fake = Scalar::random(rng);
        let z_fake = Scalar::random(rng);
        let mut a = [RistrettoPoint::default(); 2];
        let mut b = [RistrettoPoint::default(); 2];
        a[fake] = RistrettoPoint::mul_base(&z_fake) - e_fake * ciphertext.c1;
        b[fake] = z_fake * public.point() - e_fake * branch_target(&ciphertext, fake);

        // The branch it can answer commits first and responds after the
        // challenge, as an ordinary Schnorr proof would.
        let nonce = Scalar::random(rng);
        a[real] = RistrettoPoint::mul_base(&nonce);
        b[real] = nonce * public.point();

        let total = challenge(public, &ciphertext, &a, &b);
        let e_real = total - e_fake;
        let mut z = [Scalar::ZERO; 2];
        z[fake] = z_fake;
        z[real] = nonce + e_real * mask;

        let mut e = [Scalar::ZERO; 2];
        e[fake] = e_fake;
        e[real] = e_real;
        Self {
            ciphertext,
            proof: BitProof { e, z },
        }
    }

    pub fn ciphertext(&self) -> &Ciphertext {
        &self.ciphertext
    }

    /// Wire form: the ciphertext's two points, then the proof's four scalars.
    /// The commitments are not among them; a verifier derives those.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(CIPHERTEXT_LEN + BIT_PROOF_LEN);
        for point in [self.ciphertext.c1, self.ciphertext.c2] {
            bytes.extend_from_slice(point.compress().as_bytes());
        }
        for scalar in [
            self.proof.e[0],
            self.proof.e[1],
            self.proof.z[0],
            self.proof.z[1],
        ] {
            bytes.extend_from_slice(scalar.as_bytes());
        }
        bytes
    }

    /// Rejects anything that is not a canonical encoding.
    ///
    /// Parsing is where an adversary's bytes first meet this code, so
    /// non-canonical points and unreduced scalars are refused here rather than
    /// being carried further in a form the proof algebra did not expect.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != CIPHERTEXT_LEN + BIT_PROOF_LEN {
            return None;
        }
        let mut points = [RistrettoPoint::default(); 2];
        for (index, point) in points.iter_mut().enumerate() {
            let mut compressed = [0u8; 32];
            compressed.copy_from_slice(&bytes[index * 32..(index + 1) * 32]);
            *point = CompressedRistretto(compressed).decompress()?;
        }
        let mut scalars = [Scalar::ZERO; 4];
        for (index, scalar) in scalars.iter_mut().enumerate() {
            let at = CIPHERTEXT_LEN + index * 32;
            let mut raw = [0u8; 32];
            raw.copy_from_slice(&bytes[at..at + 32]);
            // Non-canonical encodings are refused rather than reduced: two
            // spellings of one scalar would be two spellings of one proof.
            *scalar = Option::<Scalar>::from(Scalar::from_canonical_bytes(raw))?;
        }
        Some(Self {
            ciphertext: Ciphertext {
                c1: points[0],
                c2: points[1],
            },
            proof: BitProof {
                e: [scalars[0], scalars[1]],
                z: [scalars[2], scalars[3]],
            },
        })
    }

    #[must_use]
    pub fn verify(&self, public: PublicKey) -> bool {
        let BitProof { e, z } = &self.proof;
        let mut a = [RistrettoPoint::default(); 2];
        let mut b = [RistrettoPoint::default(); 2];
        for branch in 0..2 {
            a[branch] = RistrettoPoint::mul_base(&z[branch]) - e[branch] * self.ciphertext.c1;
            b[branch] =
                z[branch] * public.point() - e[branch] * branch_target(&self.ciphertext, branch);
        }
        e[0] + e[1] == challenge(public, &self.ciphertext, &a, &b)
    }
}
