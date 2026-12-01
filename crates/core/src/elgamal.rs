//! Lifted ElGamal over Ristretto.
//!
//! "Lifted" means the plaintext rides in the exponent: a ciphertext encrypts
//! `m` as `m * G` rather than as a group element derived from `m`. That makes
//! the scheme additively homomorphic, which is what lets the recipient of an
//! encrypted range derive comparison predicates from it without being able to
//! read it.
//!
//! The cost is that decryption has to recover `m` from `m * G`, which is a
//! discrete log. That is only tractable for small plaintexts, and it is why
//! this module caps what it will decrypt.

use curve25519_dalek::constants::RISTRETTO_BASEPOINT_POINT;
use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use rand_core::{CryptoRng, RngCore};

/// Largest plaintext `decrypt` will search for.
///
/// Decryption is a brute-force discrete log, so this bounds the work. It has to
/// cover a band index and any sum of band indices the protocol forms, with room
/// to spare, but it must stay small enough that the search is instant.
pub const MAX_PLAINTEXT: u8 = u8::MAX;

#[derive(Clone)]
pub struct SecretKey(Scalar);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicKey(RistrettoPoint);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ciphertext {
    /// `r * G`, the randomness the recipient needs to strip the mask.
    pub(crate) c1: RistrettoPoint,
    /// `m * G + r * pk`, the masked plaintext.
    pub(crate) c2: RistrettoPoint,
}

/// Componentwise, which adds the plaintexts because they sit in the exponent.
impl core::ops::Add for Ciphertext {
    type Output = Ciphertext;

    fn add(self, other: Ciphertext) -> Ciphertext {
        Ciphertext {
            c1: self.c1 + other.c1,
            c2: self.c2 + other.c2,
        }
    }
}

impl SecretKey {
    pub fn random<R: RngCore + CryptoRng>(rng: &mut R) -> Self {
        Self(Scalar::random(rng))
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(RistrettoPoint::mul_base(&self.0))
    }

    /// Whether the plaintext is zero, without recovering it.
    ///
    /// This is the only question the protocol ever asks of a blinded
    /// ciphertext, and it is answerable for any plaintext rather than only
    /// small ones, because it compares a point against the identity instead of
    /// searching for a discrete log. That is what lets a blinding multiplier be
    /// a full random scalar.
    pub fn decrypts_to_zero(&self, ciphertext: &Ciphertext) -> bool {
        ciphertext.c2 - ciphertext.c1 * self.0 == RistrettoPoint::default()
    }

    /// Recovers the plaintext, or `None` if it is not in `0..=MAX_PLAINTEXT`.
    ///
    /// A `None` is not a decryption failure in the usual sense: the ciphertext
    /// decrypted fine, but to a value outside the range the protocol admits,
    /// which means whoever built it was not following the protocol.
    pub fn decrypt(&self, ciphertext: &Ciphertext) -> Option<u8> {
        let lifted = ciphertext.c2 - ciphertext.c1 * self.0;
        let mut candidate = RistrettoPoint::default();
        for plaintext in 0..=MAX_PLAINTEXT {
            if candidate == lifted {
                return Some(plaintext);
            }
            candidate += RISTRETTO_BASEPOINT_POINT;
        }
        None
    }
}

impl SecretKey {
    pub(crate) fn to_scalar_bytes(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    pub(crate) fn from_scalar_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 32 {
            return None;
        }
        let mut raw = [0u8; 32];
        raw.copy_from_slice(bytes);
        Option::<Scalar>::from(Scalar::from_canonical_bytes(raw)).map(Self)
    }
}

impl PublicKey {
    pub fn encrypt<R: RngCore + CryptoRng>(&self, plaintext: u8, rng: &mut R) -> Ciphertext {
        self.encrypt_with(plaintext, Scalar::random(rng))
    }

    /// Encrypts with caller-supplied randomness, which the well-formedness
    /// proofs need so a proof and the ciphertext it describes share the same
    /// `r`.
    pub(crate) fn encrypt_with(&self, plaintext: u8, mask: Scalar) -> Ciphertext {
        Ciphertext {
            c1: RistrettoPoint::mul_base(&mask),
            c2: RistrettoPoint::mul_base(&Scalar::from(plaintext)) + self.0 * mask,
        }
    }

    pub(crate) fn point(self) -> RistrettoPoint {
        self.0
    }

    pub fn to_bytes(self) -> [u8; 32] {
        self.0.compress().to_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 32 {
            return None;
        }
        let mut raw = [0u8; 32];
        raw.copy_from_slice(bytes);
        CompressedRistretto(raw).decompress().map(Self)
    }
}

impl Ciphertext {
    /// A known value with no randomness, so anyone can build it.
    ///
    /// Safe to use as an operand because it is only ever combined with
    /// randomised ciphertexts and the result is blinded before it leaves. On
    /// its own it hides nothing, and nothing here relies on it hiding
    /// anything.
    pub(crate) fn encrypting_constant(plaintext: u8) -> Self {
        Self {
            c1: RistrettoPoint::default(),
            c2: RistrettoPoint::mul_base(&Scalar::from(plaintext)),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(64);
        bytes.extend_from_slice(self.c1.compress().as_bytes());
        bytes.extend_from_slice(self.c2.compress().as_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 64 {
            return None;
        }
        let point = |slice: &[u8]| {
            let mut raw = [0u8; 32];
            raw.copy_from_slice(slice);
            CompressedRistretto(raw).decompress()
        };
        Some(Self {
            c1: point(&bytes[..32])?,
            c2: point(&bytes[32..])?,
        })
    }
}

impl core::ops::Sub for Ciphertext {
    type Output = Ciphertext;

    fn sub(self, other: Ciphertext) -> Ciphertext {
        Ciphertext {
            c1: self.c1 - other.c1,
            c2: self.c2 - other.c2,
        }
    }
}

/// Scales the plaintext. Used to blind: a random nonzero multiple keeps
/// whether the plaintext is zero and destroys what else it was.
impl core::ops::Mul<Scalar> for Ciphertext {
    type Output = Ciphertext;

    fn mul(self, scalar: Scalar) -> Ciphertext {
        Ciphertext {
            c1: self.c1 * scalar,
            c2: self.c2 * scalar,
        }
    }
}
