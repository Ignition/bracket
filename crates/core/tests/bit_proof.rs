use bracket_core::{EncryptedBit, SecretKey, BIT_PROOF_LEN, CIPHERTEXT_LEN};
use rand::rngs::OsRng;

#[test]
fn an_encrypted_bit_survives_a_round_trip_through_bytes() {
    let public = SecretKey::random(&mut OsRng).public();
    for bit in [false, true] {
        let sent = EncryptedBit::new(public, bit, &mut OsRng);
        let received = EncryptedBit::from_bytes(&sent.to_bytes()).expect("honest bytes must parse");
        assert_eq!(received, sent);
        assert!(
            received.verify(public),
            "proof did not survive the round trip"
        );
    }
}

/// C3.1, the attack the proofs exist to stop.
///
/// An adversary wants a ciphertext holding a band index where a bit belongs,
/// because then a single oblivious selection returns the recipient's exact
/// endpoint instead of one bit. Producing the ciphertext is trivial; the
/// question is whether a proof can be found for it. Here the adversary tries
/// the cheapest route and borrows an honest proof, splicing it onto the
/// malicious ciphertext at the documented byte boundary.
#[test]
fn a_ciphertext_holding_more_than_a_bit_cannot_borrow_an_honest_proof() {
    let public = SecretKey::random(&mut OsRng).public();
    for value in 2..=16u8 {
        let smuggled = public.encrypt(value, &mut OsRng);
        for honest_bit in [false, true] {
            let honest = EncryptedBit::new(public, honest_bit, &mut OsRng);
            let mut spliced = smuggled.to_bytes();
            spliced.extend_from_slice(&honest.to_bytes()[CIPHERTEXT_LEN..]);

            if let Some(forged) = EncryptedBit::from_bytes(&spliced) {
                assert!(
                    !forged.verify(public),
                    "a ciphertext holding {value} passed the bit proof by \
                     borrowing the proof for {honest_bit}"
                );
            }
        }
    }
}

/// A proof is bound to the key it was made under, so one harvested from another
/// round cannot be replayed into this one.
#[test]
fn a_proof_does_not_verify_under_a_different_key() {
    let mine = SecretKey::random(&mut OsRng).public();
    let theirs = SecretKey::random(&mut OsRng).public();
    let encrypted = EncryptedBit::new(mine, true, &mut OsRng);
    assert!(encrypted.verify(mine));
    assert!(
        !encrypted.verify(theirs),
        "proof verified under a key it was not made for"
    );
}

/// Every byte of the encoding is load-bearing: none can be altered without the
/// result being refused, either at parse time or by the proof.
#[test]
fn no_single_byte_of_an_encrypted_bit_can_be_altered() {
    let public = SecretKey::random(&mut OsRng).public();
    let honest = EncryptedBit::new(public, true, &mut OsRng).to_bytes();
    for byte in 0..honest.len() {
        let mut tampered = honest.clone();
        tampered[byte] ^= 0b1000_0000;
        if let Some(parsed) = EncryptedBit::from_bytes(&tampered) {
            assert!(
                !parsed.verify(public),
                "flipping the top bit of byte {byte} left a verifying proof"
            );
        }
    }
}

/// Scalars and points have encodings that represent no value, and several byte
/// strings can denote the same scalar once reduced. Accepting either would let
/// an adversary hand the proof algebra operands it was not designed for, and
/// would make the wire form non-canonical, so two different payloads could
/// describe one proof.
#[test]
fn non_canonical_encodings_are_refused_at_the_boundary() {
    let public = SecretKey::random(&mut OsRng).public();
    let honest = EncryptedBit::new(public, true, &mut OsRng).to_bytes();
    // The proof is scalars and nothing else, so they begin where the
    // ciphertext ends. Derived rather than written out, so a change to the
    // proof's shape moves this with it.
    let scalars_start = CIPHERTEXT_LEN;

    // All ones exceeds the group order in every scalar position.
    for scalar in 0..BIT_PROOF_LEN / 32 {
        let mut unreduced = honest.clone();
        let at = scalars_start + scalar * 32;
        unreduced[at..at + 32].fill(0xff);
        assert!(
            EncryptedBit::from_bytes(&unreduced).is_none(),
            "an unreduced scalar in position {scalar} was accepted"
        );
    }

    // A wrong length must be refused rather than read past or padded.
    for length in [0, honest.len() - 1, honest.len() + 1] {
        let mut wrong = honest.clone();
        wrong.resize(length, 0);
        assert!(
            EncryptedBit::from_bytes(&wrong).is_none(),
            "an encoding of {length} bytes was accepted"
        );
    }
}

/// The serialised size is a design constant: it multiplies by the number of
/// encrypted bits and lands directly in the link length.
#[test]
fn the_serialised_size_is_the_documented_one() {
    let public = SecretKey::random(&mut OsRng).public();
    let encrypted = EncryptedBit::new(public, true, &mut OsRng);
    assert_eq!(encrypted.to_bytes().len(), CIPHERTEXT_LEN + BIT_PROOF_LEN);
}

#[test]
fn an_honestly_built_bit_verifies() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();
    for bit in [false, true] {
        let encrypted = EncryptedBit::new(public, bit, &mut OsRng);
        assert!(
            encrypted.verify(public),
            "an honest encryption of {bit} failed its own proof"
        );
        assert_eq!(secret.decrypt(encrypted.ciphertext()), Some(bit as u8));
    }
}

/// The proof must not say which bit it is about.
///
/// The argument is that every scalar on the wire is uniform whichever branch
/// is the real one: the fabricated branch's challenge and response are drawn
/// at random, and the real branch's response is a fresh nonce plus a multiple
/// of the mask, which is uniform because the nonce is. So the four scalars
/// have the same distribution either way.
///
/// The argument is worth checking because the way it breaks is not subtle. If
/// a later change let the real branch sit in a fixed slot, or left a field
/// constant for one value of the bit, the bit would be readable off the wire
/// by anyone holding the link. This looks for that: a byte position whose
/// average differs between the two classes is a byte position that leaks.
#[test]
fn a_proof_does_not_betray_its_bit() {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    let mut rng = StdRng::seed_from_u64(0x6269_745f_7a6b);
    let public = SecretKey::random(&mut rng).public();

    const RUNS: usize = 400;
    let mut totals = [[0u64; 2]; BIT_PROOF_LEN];

    for run in 0..RUNS {
        for (index, bit) in [false, true].into_iter().enumerate() {
            let bytes = EncryptedBit::new(public, bit, &mut rng).to_bytes();
            // The proof only; the ciphertext ahead of it is a different claim.
            for (position, byte) in bytes[CIPHERTEXT_LEN..].iter().enumerate() {
                totals[position][index] += u64::from(*byte);
            }
        }
        let _ = run;
    }

    // What matters is that the two classes agree, not what they agree on: the
    // top byte of a scalar is never uniform over 0..=255, because a scalar is
    // reduced modulo a group order just under 2^252 and so its high byte
    // never exceeds 0x10. That is true of a proof of either bit, which is the
    // whole point.
    for (position, counts) in totals.iter().enumerate() {
        let gap = (counts[0] as f64 - counts[1] as f64).abs() / RUNS as f64;
        let ceiling = if position % 32 == 31 { 3.0 } else { 25.0 };
        assert!(
            gap < ceiling,
            "byte {position} averages {:.1} in a proof of false and {:.1} in one of \
             true, a difference of {gap:.1}: that byte is telling them apart",
            counts[0] as f64 / RUNS as f64,
            counts[1] as f64 / RUNS as f64,
        );
    }
}
