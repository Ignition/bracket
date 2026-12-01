use bracket_core::{SecretKey, MAX_PLAINTEXT};
use rand::rngs::OsRng;

/// The property the whole protocol rests on: a recipient who cannot read a
/// ciphertext can still combine it with others and hand back something the
/// holder of the key can read.
#[test]
fn ciphertexts_add_to_the_sum_of_their_plaintexts() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();
    for left in [0u8, 1, 7, 16] {
        for right in [0u8, 1, 9, 16] {
            let combined = public.encrypt(left, &mut OsRng) + public.encrypt(right, &mut OsRng);
            assert_eq!(
                secret.decrypt(&combined),
                Some(left + right),
                "adding ciphertexts for {left} and {right} did not give their sum"
            );
        }
    }
}

/// A plaintext beyond the searched range is reported as unreadable rather than
/// as some other value, because the only way to produce one is to disregard the
/// protocol, and that has to be distinguishable from an honest message.
#[test]
fn a_plaintext_outside_the_admitted_range_does_not_decrypt() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();
    let ciphertext = public.encrypt(MAX_PLAINTEXT, &mut OsRng);
    assert_eq!(secret.decrypt(&ciphertext), Some(MAX_PLAINTEXT));
    let beyond = ciphertext + public.encrypt(1, &mut OsRng);
    assert_eq!(secret.decrypt(&beyond), None);
}

#[test]
fn encrypting_then_decrypting_returns_the_plaintext() {
    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public();
    for plaintext in 0..=16u8 {
        let ciphertext = public.encrypt(plaintext, &mut OsRng);
        assert_eq!(secret.decrypt(&ciphertext), Some(plaintext));
    }
}
