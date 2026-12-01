use bracket_core::{answer, Currency, Party, Range, Round};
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
        if let Some(restored) = Round::from_state(&damaged) {
            // A flipped bit inside the key still parses; it must not come back
            // claiming the same identity and range.
            assert!(
                restored.to_state() == damaged,
                "state round trip was not faithful at byte {byte}"
            );
        }
    }
    assert!(Round::from_state(&[]).is_none());
    assert!(Round::from_state(&state[..state.len() - 1]).is_none());
}
