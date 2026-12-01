use bracket_core::{answer, Currency, Party, Range, Round};
use rand::rngs::OsRng;
use rand::Rng;

fn r(lo: u8, hi: u8) -> Range {
    Range::new(lo, hi).expect("test range must be valid")
}

fn me() -> Party {
    Party::new("Asker").expect("a valid name")
}

fn them() -> Party {
    Party::new("Answerer").expect("a valid name")
}

/// Pairs chosen to hit every relation, so the end-to-end test is not merely
/// exercising one branch many times.
fn covering_pairs() -> Vec<(Range, Range)> {
    vec![
        (r(10, 14), r(20, 24)), // above
        (r(20, 24), r(10, 14)), // below
        (r(20, 22), r(18, 25)), // brackets
        (r(18, 25), r(20, 22)), // inside
        (r(20, 24), r(22, 27)), // covers upper
        (r(20, 24), r(17, 22)), // covers lower
        (r(30, 33), r(30, 33)), // identical, folds into brackets
    ]
}

/// The whole point, end to end: both sides learn how the other's range sits
/// relative to their own, and neither sends a plaintext endpoint.
#[test]
fn a_round_trip_gives_both_sides_the_true_relation() {
    for (mine, theirs) in covering_pairs() {
        let round = Round::open(mine, me(), Currency::Gbp, &mut OsRng);

        let invite = round.invite_for(&them());
        let reply_envelope =
            answer(&invite, theirs, &mut OsRng).expect("an honest invite must be answerable");

        let reply = round
            .read_reply(&reply_envelope)
            .expect("an honest reply must be readable");
        assert_eq!(
            reply.relation(),
            mine.relation_to(theirs),
            "asker's reading for {mine:?} against {theirs:?}"
        );
    }
}

/// Covers the pairs the fixed list does not. Exhaustive coverage lives at the
/// two levels where it is affordable: the comparison primitive is checked for
/// every pair of endpoint values, and the relation is checked for every pair of
/// ranges. This samples the composition of the two.
#[test]
fn a_round_trip_agrees_with_the_reference_relation_on_random_pairs() {
    let mut rng = OsRng;
    let all: Vec<Range> = Range::all().collect();
    for _ in 0..40 {
        let mine = all[rng.gen_range(0..all.len())];
        let theirs = all[rng.gen_range(0..all.len())];

        let round = Round::open(mine, me(), Currency::Gbp, &mut OsRng);
        let reply_envelope = answer(&round.invite_for(&them()), theirs, &mut OsRng).unwrap();
        let reply = round.read_reply(&reply_envelope).unwrap();
        assert_eq!(
            reply.relation(),
            mine.relation_to(theirs),
            "{mine:?} against {theirs:?}"
        );
    }
}

/// A reply belongs to the question it answers. Otherwise an answer gathered in
/// one round could be presented as an answer in another, where the asker's
/// committed range is different.
#[test]
fn a_reply_from_another_round_is_refused() {
    let first = Round::open(r(10, 14), me(), Currency::Gbp, &mut OsRng);
    let second = Round::open(r(10, 14), me(), Currency::Gbp, &mut OsRng);

    let reply = answer(&first.invite_for(&them()), r(20, 24), &mut OsRng).unwrap();
    assert!(
        second.read_reply(&reply).is_err(),
        "a reply to one round was accepted by another"
    );
}

/// The revoke guarantee. Closing a round destroys its key, and after that a
/// reply that arrives cannot be read at all, so the asker cannot learn what
/// someone said even if they want to.
#[test]
fn a_reply_is_unreadable_once_the_round_is_closed() {
    let round = Round::open(r(10, 14), me(), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&them());
    let reply = answer(&invite, r(20, 24), &mut OsRng).unwrap();

    // Readable while open.
    assert!(round.read_reply(&reply).is_ok());

    let closed = round.close();
    assert!(
        closed.read_reply(&reply).is_err(),
        "a closed round could still read a reply, so revoke has no force"
    );
}

#[test]
fn an_invite_is_not_mistaken_for_a_reply() {
    let round = Round::open(r(10, 14), me(), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&them());
    assert!(round.read_reply(&invite).is_err());
    assert!(answer(&invite, r(20, 24), &mut OsRng).is_ok());

    let reply = answer(&invite, r(20, 24), &mut OsRng).unwrap();
    assert!(answer(&reply, r(20, 24), &mut OsRng).is_err());
}

/// The answerer must not accept an invite whose encrypted endpoints are not
/// proved to be bits, because that is the attack that turns one reply into a
/// full disclosure of the answerer's own range.
#[test]
fn an_invite_with_unproved_endpoints_is_refused() {
    let round = Round::open(r(10, 14), me(), Currency::Gbp, &mut OsRng);
    let mut bytes = round.invite_for(&them()).to_bytes();
    // Corrupt deep inside the proof region, past the envelope header and the
    // public key, leaving the length and framing intact.
    let at = bytes.len() / 2;
    bytes[at] ^= 0b0100_0000;

    match bracket_core::Envelope::from_bytes(&bytes) {
        Err(_) => {} // refused as damaged, which is also correct
        Ok(envelope) => assert!(
            answer(&envelope, r(20, 24), &mut OsRng).is_err(),
            "an invite with a broken proof was answered"
        ),
    }
}
