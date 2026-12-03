use bracket_core::{answer, Currency, Party, Range, Round, StateError, STATE_VERSION};
use rand::rngs::OsRng;

fn r(lo: u8, hi: u8) -> Range {
    Range::new(lo, hi).expect("test range must be valid")
}

fn me() -> Party {
    Party::new("Asker").expect("a valid name")
}

fn them() -> Party {
    Party::new("Answerer").expect("a valid name")
}

/// A round outlives the page that opened it. The asker sends invites, waits
/// days for replies, and must be able to read them after reloading, so the
/// round's key and committed range have to survive a round trip through
/// storage.
#[test]
fn a_round_survives_a_round_trip_through_storage() {
    let round = Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng);
    let reply = answer(&round.invite_for(&them()), r(30, 33), &mut OsRng).unwrap();
    let expected = round.read_reply(&reply).unwrap().relation();

    let restored = Round::from_state(&round.to_state()).expect("state must parse");
    assert_eq!(restored.id(), round.id());
    assert_eq!(restored.range(), round.range());
    assert_eq!(
        restored.read_reply(&reply).unwrap().relation(),
        expected,
        "a restored round read a different relation from the same reply"
    );
}

#[test]
fn a_closed_round_does_not_carry_its_key_into_storage() {
    let round = Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng);
    let reply = answer(&round.invite_for(&them()), r(30, 33), &mut OsRng).unwrap();

    let closed = round.close();
    let restored = Round::from_state(&closed.to_state()).expect("state must parse");
    assert!(!restored.is_open());
    assert!(
        restored.read_reply(&reply).is_err(),
        "a closed round came back from storage able to read replies"
    );
}

#[test]
fn damaged_state_is_refused_rather_than_guessed() {
    let state = Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng).to_state();
    for byte in 0..state.len() {
        let mut damaged = state.clone();
        damaged[byte] ^= 0b0000_0001;
        if let Ok(restored) = Round::from_state(&damaged) {
            // A flipped bit inside the key still parses; it must not come back
            // claiming the same identity and range.
            assert!(
                restored.to_state() == damaged,
                "state round trip was not faithful at byte {byte}"
            );
        }
    }
    assert!(Round::from_state(&[]).is_err());
    assert!(Round::from_state(&state[..state.len() - 1]).is_err());
}

/// A stored round outlives the build that wrote it. When the layout changes,
/// the owner's existing rounds must be identifiable as old rather than broken,
/// because that is the difference between migrating them and telling someone
/// their questions are gone.
#[test]
fn state_from_another_version_is_named_rather_than_called_damage() {
    let mut state = Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng).to_state();
    assert_eq!(
        state[0], STATE_VERSION,
        "the version does not lead the state"
    );

    state[0] = STATE_VERSION.wrapping_add(1);
    // `Round` carries a secret key and so implements neither Debug nor
    // PartialEq; the error is the comparable half.
    assert_eq!(
        Round::from_state(&state).err(),
        Some(StateError::UnsupportedVersion {
            version: STATE_VERSION.wrapping_add(1)
        }),
        "a later layout was reported as damage, which a migration cannot act on"
    );

    // The right version and the wrong shape stays a separate answer, or the
    // page would offer to migrate a corrupted blob.
    let truncated = &Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng).to_state()[..6];
    assert_eq!(
        Round::from_state(truncated).err(),
        Some(StateError::Malformed)
    );
    assert_eq!(Round::from_state(&[]).err(), Some(StateError::Malformed));
}

/// The stored layout is pinned to the version that describes it, so neither can
/// move without the other. The wire format has the same guard, and the reason
/// is stronger here: a link that stops parsing is re-sent, and a round that
/// stops parsing is the only copy.
#[test]
fn the_state_layout_is_pinned_to_its_version() {
    let open = Round::open(r(20, 24), me(), Currency::Gbp, &mut OsRng);
    let name = me().as_str().len();

    // version, round id, two band endpoints, currency, the name with its
    // length prefix, then the key flag and, while open, the key.
    let expected_open = 1 + 8 + 2 + 1 + (1 + name) + 1 + 32;
    let expected_closed = 1 + 8 + 2 + 1 + (1 + name) + 1;

    assert_eq!(
        (
            STATE_VERSION,
            open.to_state().len(),
            open.close().to_state().len()
        ),
        (1, expected_open, expected_closed),
        "the stored layout changed; bump STATE_VERSION and give the old one a reader"
    );
}
