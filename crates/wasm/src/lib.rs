//! Browser bindings.
//!
//! State is handed back to the page as an opaque string rather than kept here,
//! so the page owns persistence and this layer stays a pure function of its
//! inputs. Payloads are returned as URL fragments, which browsers never send
//! to the server, so the host that serves the app never sees a message.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use wasm_bindgen::prelude::*;

use bracket_core::{
    answer as core_answer, band_bounds, read_invite, Currency, Envelope, Leg, Party, Range,
    Relation, Round, StateError, BANDS, MAX_NAME_BYTES, MAX_WIDTH, PAY_CEILING, PAY_FLOOR,
};

fn fail(message: &str) -> JsError {
    JsError::new(message)
}

fn decode(encoded: &str) -> Result<Vec<u8>, JsError> {
    URL_SAFE_NO_PAD
        .decode(encoded.trim())
        .map_err(|_| fail("that is not a valid payload"))
}

fn envelope_from(fragment: &str) -> Result<Envelope, JsError> {
    // Tolerate a whole pasted URL as well as a bare fragment, because that is
    // what someone will have in their clipboard.
    let fragment = fragment.trim();
    let tail = fragment.rsplit('#').next().unwrap_or(fragment);
    Envelope::from_fragment(tail).map_err(|error| match error {
        bracket_core::FragmentError::Damaged => fail(
            "this link arrived damaged. Chat apps and mail clients sometimes \
             break long links: ask for it again, or paste it from the original \
             message.",
        ),
        // Which way the version differs decides whether there is anything the
        // reader can do. A newer link needs the page caught up. An older one
        // needs no reload, because no reload will ever reach a format this
        // build has already left behind, and saying otherwise sends someone
        // round a loop that cannot end. Stored invites make the older case the
        // one that actually happens: they are kept as raw links and opened
        // whenever their owner gets round to it.
        bracket_core::FragmentError::UnsupportedVersion { version }
            if version > Envelope::FORMAT_VERSION =>
        {
            fail(
                "this link was made by a newer version of the app. Reload the \
                 page to pick it up, then open the link again.",
            )
        }
        bracket_core::FragmentError::UnsupportedVersion { .. } => fail(
            "this link was made by an older version of Bracket, which this page \
             can no longer read. Ask for a new one.",
        ),
        _ => fail("that does not look like a Bracket link"),
    })
}

fn range_from(lo: u8, hi: u8) -> Result<Range, JsError> {
    Range::new(lo, hi).map_err(|error| match error {
        bracket_core::RangeError::TooWide { width } => fail(&format!(
            "a range may span at most {MAX_WIDTH} bands, and that one spans {width}. \
             A narrower range is a real view; the whole axis is not."
        )),
        bracket_core::RangeError::Inverted { .. } => fail("that range runs backwards"),
        bracket_core::RangeError::OffAxis { band } => fail(&format!("band {band} is off the axis")),
    })
}

fn currency_from(code: &str) -> Result<Currency, JsError> {
    Currency::from_code(code).ok_or_else(|| {
        fail(&format!(
            "{code} is not one of the currencies this axis is sized for"
        ))
    })
}

fn party_from(name: &str) -> Result<Party, JsError> {
    Party::new(name).map_err(|error| match error {
        bracket_core::PartyError::Empty => fail("a name is needed, so replies can be told apart"),
        bracket_core::PartyError::TooLong { bytes } => fail(&format!(
            "that name is {bytes} bytes and the limit is {MAX_NAME_BYTES}, \
             so a long one cannot push a link past what a chat app carries"
        )),
        bracket_core::PartyError::Unprintable => fail("names cannot contain control characters"),
    })
}

fn name(relation: Relation) -> &'static str {
    match relation {
        Relation::Above => "above",
        Relation::Below => "below",
        Relation::Brackets => "brackets",
        Relation::Inside => "inside",
        Relation::CoversUpper => "covers_upper",
        Relation::CoversLower => "covers_lower",
    }
}

fn quote(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The pay axis as JSON, for the band picker.
#[wasm_bindgen]
pub fn axis() -> String {
    let bands: Vec<String> = (1..=BANDS)
        .map(|band| {
            let (lo, hi) = band_bounds(band).expect("every band has bounds");
            format!(r#"{{"band":{band},"lo":{lo:.0},"hi":{hi:.0}}}"#)
        })
        .collect();
    let currencies: Vec<String> = Currency::ALL
        .iter()
        .map(|currency| format!(r#""{}""#, currency.code()))
        .collect();
    format!(
        r#"{{"format":{},"bands":{BANDS},"maxWidth":{MAX_WIDTH},"floor":{PAY_FLOOR:.0},"ceiling":{PAY_CEILING:.0},"currencies":[{}],"table":[{}]}}"#,
        Envelope::FORMAT_VERSION,
        currencies.join(","),
        bands.join(",")
    )
}

/// Which message a pasted link is, so the page can route it without guessing.
#[wasm_bindgen(js_name = legOf)]
pub fn leg_of(fragment: &str) -> Result<String, JsError> {
    let envelope = envelope_from(fragment)?;
    Ok(match envelope.leg() {
        Leg::Invite => "invite",
        Leg::Response => "response",
    }
    .to_string())
}

#[wasm_bindgen(js_name = openRound)]
pub fn open_round(lo: u8, hi: u8, my_name: &str, currency: &str) -> Result<String, JsError> {
    let range = range_from(lo, hi)?;
    let me = party_from(my_name)?;
    let money = currency_from(currency)?;
    let round = Round::open(range, me, money, &mut rand_core::OsRng);
    Ok(format!(
        r#"{{"state":"{}","me":"{}","currency":"{}"}}"#,
        URL_SAFE_NO_PAD.encode(round.to_state()),
        quote(round.me().as_str()),
        round.currency().code()
    ))
}

/// One invite per friend, named for them, so a reply can be attributed.
#[wasm_bindgen(js_name = inviteFor)]
pub fn invite_for(state: &str, friend_name: &str) -> Result<String, JsError> {
    let round = round_from(state)?;
    if !round.is_open() {
        return Err(fail("this round is closed, so it cannot issue invites"));
    }
    let friend = party_from(friend_name)?;
    Ok(round.invite_for(&friend).to_fragment())
}

/// Who an invite says it is from and to, readable before deciding to answer.
/// Both are labels the sender chose; nothing authenticates them.
#[wasm_bindgen(js_name = inspectInvite)]
pub fn inspect_invite(fragment: &str) -> Result<String, JsError> {
    let envelope = envelope_from(fragment)?;
    let view = read_invite(&envelope).map_err(|_| fail("that invite is malformed"))?;
    // The round identifies the question being asked. It is not secret: it
    // rides in the envelope header, readable by anyone holding the link. It is
    // exposed so a recipient can tell a second copy of one question apart from
    // a second question.
    let round = envelope
        .round()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!(
        r#"{{"round":"{round}","asker":"{}","invitee":"{}","currency":"{}"}}"#,
        quote(view.asker().as_str()),
        quote(view.invitee().as_str()),
        view.currency().code()
    ))
}

/// A stored round, with the two ways it can fail kept apart.
///
/// A round saved by another build is not damage, and saying so matters: the
/// owner still has the round, and the advice is to open the version that wrote
/// it rather than to assume it is gone.
fn round_from(state: &str) -> Result<Round, JsError> {
    Round::from_state(&decode(state)?).map_err(|error| match error {
        StateError::UnsupportedVersion { .. } => fail(
            "this question was saved by a different version of Bracket, so this \
             page cannot read it.",
        ),
        StateError::Malformed => fail("that round is damaged"),
    })
}

#[wasm_bindgen(js_name = closeRound)]
pub fn close_round(state: &str) -> Result<String, JsError> {
    let round = round_from(state)?;
    Ok(URL_SAFE_NO_PAD.encode(round.close().to_state()))
}

/// One round's state in the current layout, read from whichever layout it is
/// already in.
///
/// Returns an unchanged string when it is already current, so the caller can
/// migrate a whole store and write only if something moved. Reading older
/// layouts keeps old rounds working; this is what stops that reader from having
/// to carry anything saved from now on.
#[wasm_bindgen(js_name = upgradeRound)]
pub fn upgrade_round(state: &str) -> Result<String, JsError> {
    Ok(URL_SAFE_NO_PAD.encode(round_from(state)?.to_state()))
}

#[wasm_bindgen(js_name = roundSummary)]
pub fn round_summary(state: &str) -> Result<String, JsError> {
    let round = round_from(state)?;
    let range = round.range();
    let (lo, _) = band_bounds(range.lo()).expect("valid band");
    let (_, hi) = band_bounds(range.hi()).expect("valid band");
    Ok(format!(
        r#"{{"open":{},"me":"{}","currency":"{}","lo":{},"hi":{},"payLo":{lo:.0},"payHi":{hi:.0}}}"#,
        round.is_open(),
        quote(round.me().as_str()),
        round.currency().code(),
        range.lo(),
        range.hi()
    ))
}

/// The answerer's whole side of one exchange.
#[wasm_bindgen(js_name = answerInvite)]
pub fn answer_invite(fragment: &str, lo: u8, hi: u8) -> Result<String, JsError> {
    let invite = envelope_from(fragment)?;
    let range = range_from(lo, hi)?;
    let view = read_invite(&invite).map_err(|_| fail("that invite is malformed"))?;
    // The recipient label goes back on the reply so the asker can file it, but
    // it is the asker's own alias for this person and means nothing to them.
    let asker = view.asker().as_str().to_string();
    let reply =
        core_answer(&invite, range, &mut rand_core::OsRng).map_err(|error| match error {
            bracket_core::ProtocolError::ProofsRejected => fail(
                "this invite's encrypted range does not prove it is well formed. \
                 Answering it could reveal your own range, so it has been refused.",
            ),
            bracket_core::ProtocolError::WrongLeg { .. } => fail("that link is not an invite"),
            _ => fail("that invite is malformed"),
        })?;
    Ok(format!(
        r#"{{"reply":"{}","asker":"{}"}}"#,
        reply.to_fragment(),
        quote(&asker)
    ))
}

#[wasm_bindgen(js_name = readReply)]
pub fn read_reply(state: &str, fragment: &str) -> Result<String, JsError> {
    let round = round_from(state)?;
    let envelope = envelope_from(fragment)?;
    let reply = round.read_reply(&envelope).map_err(|error| match error {
        bracket_core::ProtocolError::Closed => fail(
            "this round is closed and its key destroyed, so this reply can no \
             longer be read by anyone, including you.",
        ),
        bracket_core::ProtocolError::WrongRound => fail("this reply answers a different round"),
        bracket_core::ProtocolError::WrongLeg { .. } => fail("that link is not a reply"),
        _ => fail("that reply is malformed"),
    })?;
    Ok(format!(
        r#"{{"relation":"{}","responder":"{}"}}"#,
        name(reply.relation()),
        quote(reply.responder().as_str())
    ))
}
