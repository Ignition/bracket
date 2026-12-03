//! The two messages, end to end.
//!
//! The asker opens a round, which commits them to a range and to a fresh key.
//! The invite is the same for every friend, because it is only the committed
//! range. Each friend answers once, and the asker reads the ordering out of
//! the reply. Nothing travels back: the answerer learns the relation, if at
//! all, from the asker telling them.
//!
//! Closing a round drops its key. After that a reply cannot be read at all,
//! which is what gives revoking real force: the asker cannot learn what someone
//! said even if they change their mind and want to.

use rand_core::{CryptoRng, RngCore};

use crate::budget::EPHEMERAL_KEY_LEN;
use crate::comparison::{BlindedComparison, EncryptedEndpoint};
use crate::elgamal::{PublicKey, SecretKey};
use crate::party::Party;
use crate::{Comparisons, Currency, Envelope, Leg, Range, Relation, RoundId};

/// The shape of a stored round, so a later one can be told apart from damage.
///
/// Versioned separately from the wire format, because the two change for
/// different reasons: a link lives for days and a stored round lives until its
/// owner deletes it, holding the only copy of the key that reads its replies.
/// A build that adds a field here and finds an older blob has to be able to say
/// which it is, or it cannot migrate the round and cannot honestly report it as
/// lost either.
pub const STATE_VERSION: u8 = 1;

/// Why a stored round could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    /// Written by a build that laid the state out differently. The version is
    /// carried so a reader for it can be chosen, and so the owner can be told
    /// what happened rather than that their data is broken.
    UnsupportedVersion { version: u8 },
    /// The expected version, and not the expected shape.
    Malformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    /// The envelope is a different message than the one expected.
    WrongLeg { expected: Leg, found: Leg },
    /// The reply belongs to a different round, so it answers a different
    /// committed range.
    WrongRound,
    /// The body is the wrong shape, or carries a point or scalar that encodes
    /// no value.
    Malformed,
    /// An encrypted endpoint did not prove its bits are bits. Answering anyway
    /// would risk disclosing the answerer's own range in full.
    ProofsRejected,
    /// The round's key has been destroyed, so nothing can be read.
    Closed,
    /// Not addressed to this recipient, or damaged.
    NotForMe,
}

/// The asker's side of one round.
pub struct Round {
    id: RoundId,
    range: Range,
    /// Presentational, and the same for every friend in the round.
    currency: Currency,
    /// How the asker is named to friends. Unauthenticated, like every name
    /// here.
    me: Party,
    /// `None` once closed. Dropping it is what makes replies unreadable.
    secret: Option<SecretKey>,
}

/// What a friend can read off an invite before deciding whether to answer.
pub struct InviteView {
    asker: Party,
    invitee: Party,
    currency: Currency,
}

impl InviteView {
    /// Who is asking. A label they chose, not a proven identity.
    pub fn asker(&self) -> &Party {
        &self.asker
    }

    /// Which currency the asker's figures are in, so the answerer's own
    /// picker reads the same way.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Who the asker believes they are sending this to.
    pub fn invitee(&self) -> &Party {
        &self.invitee
    }
}

/// Reads the names off an invite without answering it, so a friend can see who
/// is asking before committing to a view.
pub fn read_invite(invite: &Envelope) -> Result<InviteView, ProtocolError> {
    expect_leg(invite, Leg::Invite)?;
    let (asker, rest) = Party::read_from(invite.body()).ok_or(ProtocolError::Malformed)?;
    let (invitee, rest) = Party::read_from(rest).ok_or(ProtocolError::Malformed)?;
    let currency = Currency::from_tag(*rest.first().ok_or(ProtocolError::Malformed)?)
        .ok_or(ProtocolError::Malformed)?;
    Ok(InviteView {
        asker,
        invitee,
        currency,
    })
}

/// What the asker learns from one reply.
pub struct Reply {
    relation: Relation,
    responder: Party,
}

impl Reply {
    /// How the answerer's range sits relative to the asker's.
    pub fn relation(&self) -> Relation {
        self.relation
    }

    /// Who says they answered. Self-asserted: anyone holding the invite link
    /// could have put any name here.
    pub fn responder(&self) -> &Party {
        &self.responder
    }
}

impl Round {
    pub fn open<R: RngCore + CryptoRng>(
        range: Range,
        me: Party,
        currency: Currency,
        rng: &mut R,
    ) -> Self {
        let mut id = [0u8; 8];
        rng.fill_bytes(&mut id);
        Self {
            id: RoundId::from_bytes(id),
            range,
            currency,
            me,
            secret: Some(SecretKey::random(rng)),
        }
    }

    pub fn currency(&self) -> Currency {
        self.currency
    }

    pub fn me(&self) -> &Party {
        &self.me
    }

    pub fn id(&self) -> RoundId {
        self.id
    }

    /// Everything needed to resume: the round id, the committed range, and the
    /// key if the round is still open. A closed round serialises without one,
    /// so restoring it cannot bring back the ability to read replies.
    pub fn to_state(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(13 + 32 + self.me.wire_len());
        bytes.push(STATE_VERSION);
        bytes.extend_from_slice(&self.id.as_bytes());
        bytes.push(self.range.lo());
        bytes.push(self.range.hi());
        bytes.push(self.currency.tag());
        self.me.write_into(&mut bytes);
        match &self.secret {
            Some(secret) => {
                bytes.push(1);
                bytes.extend_from_slice(&secret.to_scalar_bytes());
            }
            None => bytes.push(0),
        }
        bytes
    }

    /// Reads every version this build knows, so no round becomes unreachable
    /// because the layout moved on.
    ///
    /// There is no checksum to consult first, unlike the wire envelope: this
    /// blob only ever arrives from inside the authenticated vault, so a byte
    /// cannot change without the decryption failing. An unexpected leading
    /// byte means another build wrote it, not that it was damaged.
    pub fn from_state(bytes: &[u8]) -> Result<Self, StateError> {
        let (&first, body) = bytes.split_first().ok_or(StateError::Malformed)?;

        // The current layout is the original with a version byte in front, so
        // both are read by the same code at different offsets.
        if first == STATE_VERSION {
            if let Ok(round) = Self::read_fields(body) {
                return Ok(round);
            }
        }

        // Before the version byte the state began straight away with the round
        // id. That id is random, so its first byte is sometimes the current
        // version, which is why the versioned read above is attempted first
        // and this is a fallback rather than the other branch of an `else`.
        //
        // The two readings are not perfectly distinguishable, and nothing can
        // make them so: a reading that succeeds re-encodes to the bytes it came
        // from either way. What keeps them apart in practice is that the
        // offsets differ, so the older bytes have to pass band, currency and
        // name checks against fields that are not those fields.
        Self::read_fields(bytes).map_err(|_| {
            if first == STATE_VERSION {
                StateError::Malformed
            } else {
                StateError::UnsupportedVersion { version: first }
            }
        })
    }

    /// The fields, in the order every version has written them.
    fn read_fields(bytes: &[u8]) -> Result<Self, StateError> {
        if bytes.len() < 11 {
            return Err(StateError::Malformed);
        }
        let mut id = [0u8; 8];
        id.copy_from_slice(&bytes[..8]);
        let range = Range::new(bytes[8], bytes[9]).map_err(|_| StateError::Malformed)?;
        let currency = Currency::from_tag(bytes[10]).ok_or(StateError::Malformed)?;
        let (me, rest) = Party::read_from(&bytes[11..]).ok_or(StateError::Malformed)?;
        let secret = match rest.first().ok_or(StateError::Malformed)? {
            0 if rest.len() == 1 => None,
            1 if rest.len() == 33 => {
                Some(SecretKey::from_scalar_bytes(&rest[1..]).ok_or(StateError::Malformed)?)
            }
            _ => return Err(StateError::Malformed),
        };
        Ok(Self {
            id: RoundId::from_bytes(id),
            range,
            currency,
            me,
            secret,
        })
    }

    pub fn range(&self) -> Range {
        self.range
    }

    /// Destroys the key. Past readings already taken are unaffected; nothing
    /// further can be read.
    pub fn close(mut self) -> Self {
        self.secret = None;
        self
    }

    pub fn is_open(&self) -> bool {
        self.secret.is_some()
    }

    /// One per recipient, so replies can be told apart. The encrypted range is
    /// identical across them, being the same committed range; only the label
    /// differs.
    pub fn invite_for(&self, invitee: &Party) -> Envelope {
        let secret = self
            .secret
            .as_ref()
            .expect("a closed round cannot issue invites");
        let public = secret.public();
        let mut rng = rand_core::OsRng;

        let mut body = Vec::with_capacity(
            crate::budget::INVITE_BODY_LEN + self.me.wire_len() + invitee.wire_len(),
        );
        self.me.write_into(&mut body);
        invitee.write_into(&mut body);
        body.push(self.currency.tag());
        body.extend_from_slice(&public.to_bytes());
        for endpoint in [self.range.lo(), self.range.hi()] {
            // Endpoints travel as `band - 1` so the range to encode is
            // `0..BANDS`, which is what the bit width is sized for.
            let encrypted = EncryptedEndpoint::new(public, endpoint - 1, &mut rng);
            body.extend_from_slice(&encrypted.to_bytes());
        }
        Envelope::new(Leg::Invite, self.id, body)
    }

    pub fn read_reply(&self, envelope: &Envelope) -> Result<Reply, ProtocolError> {
        let secret = self.secret.as_ref().ok_or(ProtocolError::Closed)?;
        expect_leg(envelope, Leg::Response)?;
        if envelope.round() != self.id {
            return Err(ProtocolError::WrongRound);
        }

        let (responder, body) =
            Party::read_from(envelope.body()).ok_or(ProtocolError::Malformed)?;
        let stride = BlindedComparison::byte_len();
        if body.len() != 4 * stride {
            return Err(ProtocolError::Malformed);
        }
        let comparisons = body;

        let mut orderings = [core::cmp::Ordering::Equal; 4];
        for (index, slot) in orderings.iter_mut().enumerate() {
            let at = index * stride;
            let answer = BlindedComparison::from_bytes(&comparisons[at..at + stride])
                .ok_or(ProtocolError::Malformed)?;
            *slot = secret.resolve(&answer);
        }

        let comparisons = Comparisons::from_orderings(orderings);
        Ok(Reply {
            relation: comparisons.relation(),
            responder,
        })
    }
}

/// The answerer's whole side of the protocol: check the invite and compute
/// the four comparisons.
///
/// Nothing comes back to the answerer, so they generate no key and keep no
/// secret: there is nothing for them to store and nothing for them to lose.
///
/// The answerer is not asked to name themselves. The reply carries back the
/// label the asker put on the invite, because nothing authenticates a name
/// either way: letting the answerer pick one would buy no security, and would
/// leave the asker holding two labels for one person.
pub fn answer<R: RngCore + CryptoRng>(
    invite: &Envelope,
    range: Range,
    rng: &mut R,
) -> Result<Envelope, ProtocolError> {
    expect_leg(invite, Leg::Invite)?;

    let (_asker, rest) = Party::read_from(invite.body()).ok_or(ProtocolError::Malformed)?;
    let (invitee, rest) = Party::read_from(rest).ok_or(ProtocolError::Malformed)?;
    // The currency is read for its validity and then ignored: it decides how
    // the page prints a figure and has no part in the comparison.
    let (currency, body) = rest.split_first().ok_or(ProtocolError::Malformed)?;
    Currency::from_tag(*currency).ok_or(ProtocolError::Malformed)?;
    let endpoint_len = EncryptedEndpoint::byte_len();
    if body.len() != EPHEMERAL_KEY_LEN + 2 * endpoint_len {
        return Err(ProtocolError::Malformed);
    }
    let asker =
        PublicKey::from_bytes(&body[..EPHEMERAL_KEY_LEN]).ok_or(ProtocolError::Malformed)?;

    let mut endpoints = Vec::with_capacity(2);
    for index in 0..2 {
        let at = EPHEMERAL_KEY_LEN + index * endpoint_len;
        let endpoint = EncryptedEndpoint::from_bytes(&body[at..at + endpoint_len])
            .ok_or(ProtocolError::Malformed)?;
        // Refusing here is the defence against an asker who stored values
        // where bits belong in order to read this range out of the reply.
        if !endpoint.verify(asker) {
            return Err(ProtocolError::ProofsRejected);
        }
        endpoints.push(endpoint);
    }

    let mut reply = Vec::with_capacity(crate::budget::RESPONSE_BODY_LEN + invitee.wire_len());
    invitee.write_into(&mut reply);

    // The four comparisons the relation needs, in the order `Comparisons`
    // expects: each of the asker's endpoints against each of the answerer's.
    for mine in &endpoints {
        for theirs in [range.lo(), range.hi()] {
            let answer = BlindedComparison::compute(mine, theirs - 1, rng);
            reply.extend_from_slice(&answer.to_bytes());
        }
    }

    Ok(Envelope::new(Leg::Response, invite.round(), reply))
}

fn expect_leg(envelope: &Envelope, expected: Leg) -> Result<(), ProtocolError> {
    if envelope.leg() != expected {
        return Err(ProtocolError::WrongLeg {
            expected,
            found: envelope.leg(),
        });
    }
    Ok(())
}
