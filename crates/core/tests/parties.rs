use bracket_core::{answer, Currency, Party, PartyError, Range, Round, MAX_NAME_BYTES};
use rand::rngs::OsRng;

fn r(lo: u8, hi: u8) -> Range {
    Range::new(lo, hi).expect("test range must be valid")
}

fn party(name: &str) -> Party {
    Party::new(name).expect("test name must be valid")
}

/// A name is a label, not a credential: nothing authenticates it. It exists so
/// both sides know who they are talking to, which is what makes the follow-up
/// conversation possible. It must survive the round trip exactly, because a
/// name silently truncated or re-encoded is worse than no name.
#[test]
fn names_travel_with_the_invite_and_the_reply() {
    let round = Round::open(r(20, 24), party("Gareth"), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&party("Dave"));

    let seen = bracket_core::read_invite(&invite).expect("an honest invite must parse");
    assert_eq!(seen.asker().as_str(), "Gareth");
    assert_eq!(seen.invitee().as_str(), "Dave");

    let reply = answer(&invite, r(30, 33), &mut OsRng).unwrap();
    let read = round
        .read_reply(&reply)
        .expect("an honest reply must be readable");
    assert_eq!(read.responder().as_str(), "Dave");
}

#[test]
fn names_are_bounded_and_non_empty() {
    assert_eq!(Party::new(""), Err(PartyError::Empty));
    assert_eq!(Party::new("   "), Err(PartyError::Empty));

    let long = "a".repeat(MAX_NAME_BYTES + 1);
    assert_eq!(
        Party::new(&long),
        Err(PartyError::TooLong {
            bytes: MAX_NAME_BYTES + 1
        })
    );
    assert!(Party::new(&"a".repeat(MAX_NAME_BYTES)).is_ok());
}

#[test]
fn names_are_trimmed_but_otherwise_untouched() {
    assert_eq!(party("  Dave  ").as_str(), "Dave");
    assert_eq!(party("Zoë Müller").as_str(), "Zoë Müller");
    assert_eq!(party("Ann-Marie O'Neill").as_str(), "Ann-Marie O'Neill");
}

/// Control characters would let a name forge structure in the page that
/// displays it.
#[test]
fn names_with_control_characters_are_refused() {
    for name in ["Dave\nSarah", "Dave\u{0}", "Dave\tSarah", "a\u{7}b"] {
        assert!(
            matches!(Party::new(name), Err(PartyError::Unprintable)),
            "{name:?} was accepted"
        );
    }
}

/// Each invite names one recipient, so the asker can tell replies apart. The
/// encrypted range is identical across them, because it is the same committed
/// range: only the label differs.
#[test]
fn invites_differ_only_by_the_recipient_label() {
    let round = Round::open(r(20, 24), party("Gareth"), Currency::Gbp, &mut OsRng);
    let first = round.invite_for(&party("Dave"));
    let second = round.invite_for(&party("Sarah"));

    assert_eq!(
        bracket_core::read_invite(&first)
            .unwrap()
            .invitee()
            .as_str(),
        "Dave"
    );
    assert_eq!(
        bracket_core::read_invite(&second)
            .unwrap()
            .invitee()
            .as_str(),
        "Sarah"
    );
    assert_eq!(first.round(), second.round());
}

/// A long name must not be able to push a link past what a channel carries.
#[test]
fn the_longest_names_still_fit_the_link_budget() {
    let long = Party::new(&"W".repeat(MAX_NAME_BYTES)).unwrap();
    let round = Round::open(r(20, 24), long.clone(), Currency::Gbp, &mut OsRng);
    let invite = round.invite_for(&long);
    let fragment = invite.to_fragment();
    assert!(
        fragment.len() <= bracket_core::LINK_BUDGET_CHARS,
        "an invite with the longest allowed names is {} chars",
        fragment.len()
    );

    let reply = answer(&invite, r(30, 33), &mut OsRng).unwrap();
    assert!(reply.to_fragment().len() <= bracket_core::LINK_BUDGET_CHARS);
}
