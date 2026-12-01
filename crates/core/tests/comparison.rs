use bracket_core::{
    BlindedComparison, Ciphertext, EncryptedEndpoint, SecretKey, BANDS, CIPHERTEXT_LEN,
    ENDPOINT_BITS,
};
use core::cmp::Ordering;
use rand::rngs::OsRng;
use rand::SeedableRng;

/// Exhaustive over every pair of endpoint values. The relation is already
/// proved to follow from four of these, so getting this primitive right for
/// every input is what makes the protocol's answer correct.
#[test]
// Every value an endpoint can take, against every other: 2^ENDPOINT_BITS
// squared runs of the comparator, each doing real curve arithmetic. It is a
// proof by exhaustion over the comparator's whole domain and it is the slowest
// thing here by a wide margin, so it is run deliberately rather than on every
// `cargo test`: `uv run build.py exhaustive`, and CI on every push.
#[ignore = "exhaustive over the comparator's domain; run with --ignored"]
fn a_comparison_resolves_to_the_true_ordering_for_every_pair() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();

    for mine in 0..BANDS {
        // Encrypt once per value and reuse: the responder would receive one
        // invite and answer it, not one per candidate.
        let encrypted = EncryptedEndpoint::new(public, mine, &mut OsRng);
        assert!(
            encrypted.verify(public),
            "endpoint {mine} failed its proofs"
        );

        for theirs in 0..BANDS {
            let answer = BlindedComparison::compute(&encrypted, theirs, &mut OsRng);
            assert_eq!(
                secret.resolve(&answer),
                mine.cmp(&theirs),
                "comparing an encrypted {mine} against {theirs}"
            );
        }
    }
}

/// The responder learns nothing from building the answer, and the asker learns
/// only the ordering. In particular the asker must not be able to read any
/// value out of the returned ciphertexts, which is what the random scalar
/// multiple is for.
#[test]
fn a_comparison_carries_no_readable_magnitude() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();
    let encrypted = EncryptedEndpoint::new(public, 40, &mut OsRng);

    // Two answers to the same question must look different, or the asker could
    // recognise a repeated distance.
    let first = BlindedComparison::compute(&encrypted, 10, &mut OsRng);
    let second = BlindedComparison::compute(&encrypted, 10, &mut OsRng);
    assert_eq!(secret.resolve(&first), Ordering::Greater);
    assert_eq!(secret.resolve(&second), Ordering::Greater);
    assert_ne!(
        first.to_bytes(),
        second.to_bytes(),
        "two answers to the same comparison were byte-identical, so the \
         blinding is not random"
    );
}

/// Which slot of the greater-than vector holds the zero, read through the wire
/// form so the test uses only what a recipient would have.
fn zero_slot(secret: &SecretKey, answer: &BlindedComparison) -> Option<usize> {
    let bytes = answer.to_bytes();
    (0..ENDPOINT_BITS).find(|slot| {
        let at = slot * CIPHERTEXT_LEN;
        Ciphertext::from_bytes(&bytes[at..at + CIPHERTEXT_LEN])
            .is_some_and(|ciphertext| secret.decrypts_to_zero(&ciphertext))
    })
}

/// The slot a reply answers in must say nothing about the values.
///
/// Unshuffled, the zero sits at the most significant bit position where the
/// two values differ, which is a statement about how far apart they are: a
/// difference in the top bit means far, in the bottom bit means adjacent. The
/// relation is supposed to carry no distance at all.
///
/// Nothing else can catch this. The shuffle cannot affect correctness, because
/// the asker tests every slot and never asks which one answered, so removing
/// it leaves every other test passing.
///
/// Seeded, so the test is decided by the shuffle rather than by luck.
#[test]
fn the_slot_that_answers_says_nothing_about_the_values() {
    let mut rng = rand::rngs::StdRng::seed_from_u64(0x5a1a_0000_b0b0);
    let secret = SecretKey::random(&mut rng);
    let public = secret.public();

    // 40 against 8 differ at a high bit; unshuffled the zero would be pinned
    // to that one slot every time.
    let encrypted = EncryptedEndpoint::new(public, 40, &mut rng);

    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        let answer = BlindedComparison::compute(&encrypted, 8, &mut rng);
        assert_eq!(
            secret.resolve(&answer),
            Ordering::Greater,
            "the ordering must survive the shuffle"
        );
        if let Some(slot) = zero_slot(&secret, &answer) {
            seen.insert(slot);
        }
    }

    assert_eq!(
        seen.len(),
        ENDPOINT_BITS,
        "the answer only ever landed in slots {seen:?}, so the slot is telling \
         the asker which bit position differed"
    );
}

/// The same holds whichever bit position the values first differ at, so the
/// slot cannot be correlated with it across a round.
#[test]
fn no_bit_position_has_a_slot_of_its_own() {
    let mut rng = rand::rngs::StdRng::seed_from_u64(0x5a1a_0001_c0c0);
    let secret = SecretKey::random(&mut rng);
    let public = secret.public();

    for position in 0..ENDPOINT_BITS {
        // A pair differing exactly at `position`: equal above it, and the
        // asker's bit set there.
        let mine = 1u8 << position;
        let encrypted = EncryptedEndpoint::new(public, mine, &mut rng);

        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..48 {
            let answer = BlindedComparison::compute(&encrypted, 0, &mut rng);
            if let Some(slot) = zero_slot(&secret, &answer) {
                seen.insert(slot);
            }
        }
        assert!(
            seen.len() > 1,
            "values differing at bit {position} always answered in slot \
             {seen:?}, which names the position"
        );
    }
}
