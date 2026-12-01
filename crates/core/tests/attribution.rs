use bracket_core::{answer, Currency, Party, Range, Round};
use rand::rngs::OsRng;

fn r(lo: u8, hi: u8) -> Range {
    Range::new(lo, hi).expect("test range must be valid")
}

fn party(name: &str) -> Party {
    Party::new(name).expect("test name must be valid")
}

/// The answerer does not name themselves. The asker labelled the invite, and
/// that label comes back on the reply.
///
/// Nothing authenticates a name either way, so letting the answerer choose one
/// would buy no security while costing a form field and forcing the asker to
/// reconcile two labels for one person. The asker's own label is the one the
/// asker reads.
#[test]
fn a_reply_carries_the_label_the_asker_put_on_the_invite() {
    let round = Round::open(r(20, 24), party("Gareth"), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&party("Dave"));

    let reply = answer(&invite, r(30, 33), &mut OsRng).unwrap();
    assert_eq!(
        round.read_reply(&reply).unwrap().responder().as_str(),
        "Dave"
    );
}

/// Two friends on one round come back distinguishable, which is the whole
/// reason the label travels at all.
#[test]
fn replies_from_different_invites_are_told_apart() {
    let round = Round::open(r(20, 24), party("Gareth"), Currency::Gbp, &mut OsRng);

    let from_dave = answer(&round.invite_for(&party("Dave")), r(30, 33), &mut OsRng).unwrap();
    let from_sarah = answer(&round.invite_for(&party("Sarah")), r(10, 13), &mut OsRng).unwrap();

    assert_eq!(
        round.read_reply(&from_dave).unwrap().responder().as_str(),
        "Dave"
    );
    assert_eq!(
        round.read_reply(&from_sarah).unwrap().responder().as_str(),
        "Sarah"
    );
}

/// The answerer still learns who is asking before they commit to a view.
#[test]
fn the_answerer_is_told_who_is_asking() {
    let round = Round::open(r(20, 24), party("Gareth"), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&party("Dave"));
    let seen = bracket_core::read_invite(&invite).unwrap();
    assert_eq!(seen.asker().as_str(), "Gareth");
    assert_eq!(seen.invitee().as_str(), "Dave");
}
