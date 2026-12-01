use bracket_core::{Envelope, FragmentError, Leg, RoundId};

fn round() -> RoundId {
    RoundId::from_bytes([7; 8])
}

fn invite() -> Envelope {
    Envelope::new(Leg::Invite, round(), b"opaque body".to_vec())
}

/// The link length is a design constraint, not an outcome: the whole transport
/// is links passed through chat apps. This pins the arithmetic so a change to
/// the payload representation cannot quietly push a link past what a channel
/// will carry.
#[test]
fn fragment_length_is_predictable_from_the_body_length() {
    for body_len in [1, 2, 3, 4, 100, 1_584] {
        let envelope = Envelope::new(Leg::Invite, round(), vec![0; body_len]);
        assert_eq!(
            envelope.to_fragment().chars().count(),
            Envelope::fragment_len(body_len),
            "predicted length disagreed with the real one for a {body_len}-byte body"
        );
    }
}

#[test]
fn the_projected_invite_fits_the_link_budget() {
    let projected = Envelope::fragment_len(bracket_core::MAX_INVITE_BODY_LEN);
    assert!(
        projected <= bracket_core::LINK_BUDGET_CHARS,
        "projected invite link is {projected} chars, over the \
         {} char budget",
        bracket_core::LINK_BUDGET_CHARS
    );
}

/// Pinned exactly, not just bounded. The budget leaves plenty of headroom, so
/// a bound alone would let a representation change triple the link silently.
/// These numbers are the design; if a change needs different ones, it should
/// move them here deliberately and be visible in the diff.
///
/// The worst case is what matters, since names are variable length and a user
/// will reach the limit sooner or later.
#[test]
fn projected_link_lengths_are_the_documented_ones() {
    assert_eq!(
        Envelope::fragment_len(bracket_core::MAX_INVITE_BODY_LEN),
        4_290,
        "longest invite link length moved"
    );
    assert_eq!(
        Envelope::fragment_len(bracket_core::MAX_RESPONSE_BODY_LEN),
        3_156,
        "longest reply link length moved"
    );
}

/// The layout and the number that names it, pinned together.
///
/// This exists because of a specific mistake. The response body lost a field
/// and the version stayed where it was, so a payload written by the previous
/// build was not refused as a different version: it was read under the new
/// layout, failed a length check, and surfaced as "no round here can read that
/// answer" with nothing wrong with the round.
///
/// A version byte only helps if it moves. If you are reading this because the
/// test failed, you changed the wire format, and there are two cases. If this
/// version has been published to anybody, bump `FORMAT_VERSION` in the same
/// commit, so their payloads are refused by version rather than misread by
/// shape. If it has not, update the tuple and leave the version alone: a gap
/// in the numbering nobody ever saw is only noise.
///
/// The lengths pinned here are the `MAX_` ones, which include the names and
/// the currency. The first version of this test pinned the bare body lengths,
/// and so missed a field being added beside them.
#[test]
fn the_wire_layout_is_pinned_to_its_version() {
    assert_eq!(
        (
            Envelope::FORMAT_VERSION,
            bracket_core::ENDPOINT_BITS,
            bracket_core::MAX_INVITE_BODY_LEN,
            bracket_core::MAX_RESPONSE_BODY_LEN,
        ),
        (2, 8, 3_203, 2_353),
        "the wire format changed; see this test's note before deciding what to do"
    );
}

/// Messaging apps and mail clients wrap, truncate and mangle long URLs. A
/// mangled payload has to be reported as mangled: if it reached the crypto it
/// would fail proof verification, and telling someone their friend cheated when
/// the link merely broke in transit is the wrong answer.
#[test]
fn every_single_bit_corruption_is_detected() {
    let good = invite().to_bytes();
    for byte in 0..good.len() {
        for bit in 0..8 {
            let mut damaged = good.clone();
            damaged[byte] ^= 1 << bit;
            assert!(
                Envelope::from_bytes(&damaged).is_err(),
                "corrupting bit {bit} of byte {byte} went undetected"
            );
        }
    }
}

#[test]
fn truncation_is_detected() {
    let good = invite().to_bytes();
    for keep in 0..good.len() {
        assert!(
            Envelope::from_bytes(&good[..keep]).is_err(),
            "truncating to {keep} bytes went undetected"
        );
    }
}

/// The format has to be able to change without stranding saved backups or
/// links already sent, so an envelope from a future version must be refused by
/// name rather than misread as the current one.
#[test]
fn an_unknown_format_version_is_rejected_rather_than_guessed() {
    let mut bytes = invite().to_bytes();
    let future = Envelope::FORMAT_VERSION + 1;
    bytes[0] = future;
    assert_eq!(
        Envelope::from_bytes(&bytes),
        Err(FragmentError::UnsupportedVersion { version: future })
    );
}

#[test]
fn an_envelope_survives_a_round_trip_through_a_fragment() {
    let sent = Envelope::new(Leg::Invite, round(), b"opaque body".to_vec());
    let received = Envelope::from_fragment(&sent.to_fragment()).expect("fragment must parse");
    assert_eq!(received, sent);
}
