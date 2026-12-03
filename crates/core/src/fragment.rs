//! The wire envelope every protocol message travels in.
//!
//! Payloads ride in the URL fragment, which browsers never transmit to the
//! server, so the host that serves the app never sees a message. The body is
//! opaque here: this module is responsible only for getting bytes there and
//! back, and for refusing anything it cannot read.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

/// Which of the three messages this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    Invite,
    Response,
}

impl Leg {
    fn tag(self) -> u8 {
        match self {
            Leg::Invite => 1,
            Leg::Response => 2,
        }
    }
}

/// Identifies one round, so a reply cannot be taken for a reply to a different
/// question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoundId([u8; 8]);

impl RoundId {
    pub fn from_bytes(bytes: [u8; 8]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(self) -> [u8; 8] {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    leg: Leg,
    round: RoundId,
    body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentError {
    NotBase64,
    TooShort,
    UnsupportedVersion { version: u8 },
    UnknownLeg { tag: u8 },
    Damaged,
}

/// Version, leg tag, round id. The body follows, then the integrity tag.
pub const HEADER_LEN: usize = 1 + 1 + 8;

/// Truncated digest over everything preceding it. Four bytes costs six
/// characters of link and misses a corruption once in four billion.
///
/// This is a checksum, not a MAC: there is no key, so it establishes nothing
/// about who produced the payload. Authenticity comes from the well-formedness
/// proofs inside the body. Its only job is to tell a damaged link apart from a
/// dishonest one, because those need different things said to the user.
pub const TAG_LEN: usize = 4;

fn tag_for(bytes: &[u8]) -> [u8; TAG_LEN] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut tag = [0u8; TAG_LEN];
    tag.copy_from_slice(&digest[..TAG_LEN]);
    tag
}

impl Envelope {
    /// Bumped whenever the byte layout changes. Readers refuse versions they do
    /// not know rather than guessing, so a format change cannot silently
    /// misread an old backup or a link already sent.
    ///
    /// Version 2 added the party names, so a version 1 link carries no
    /// attribution and cannot be read as one that does.
    pub const FORMAT_VERSION: u8 = 2;

    pub fn new(leg: Leg, round: RoundId, body: Vec<u8>) -> Self {
        Self { leg, round, body }
    }

    pub fn leg(&self) -> Leg {
        self.leg
    }

    pub fn round(&self) -> RoundId {
        self.round
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The canonical form. Links carry its base64url encoding; backup and
    /// restore files carry it directly, which is what lets a friend who
    /// distrusts the hosted app move a payload into his own copy.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER_LEN + self.body.len() + TAG_LEN);
        bytes.push(Self::FORMAT_VERSION);
        bytes.push(self.leg.tag());
        bytes.extend_from_slice(&self.round.0);
        bytes.extend_from_slice(&self.body);
        bytes.extend_from_slice(&tag_for(&bytes));
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FragmentError> {
        // A body is never empty, so anything this short is a truncation.
        if bytes.len() <= HEADER_LEN + TAG_LEN {
            return Err(FragmentError::TooShort);
        }
        // The tag first, then the version. Both orders get one case wrong and
        // this is the rarer one: checking the version first reports a single
        // corrupted leading byte as a format mismatch, which sends the reader
        // to reload a page that was never behind. The tag tells damage from a
        // deliberate version, so a link that survives it and still disagrees
        // on the version really was written by another build.
        let (signed, tag) = bytes.split_at(bytes.len() - TAG_LEN);
        if tag_for(signed) != tag {
            return Err(FragmentError::Damaged);
        }
        if signed[0] != Self::FORMAT_VERSION {
            return Err(FragmentError::UnsupportedVersion { version: signed[0] });
        }
        let leg = match signed[1] {
            1 => Leg::Invite,
            2 => Leg::Response,
            tag => return Err(FragmentError::UnknownLeg { tag }),
        };
        let mut round = [0u8; 8];
        round.copy_from_slice(&signed[2..HEADER_LEN]);
        Ok(Self {
            leg,
            round: RoundId(round),
            body: signed[HEADER_LEN..].to_vec(),
        })
    }

    /// Characters a link carries for a body of this size, without building it.
    /// Lets the app check a payload against the budget before it commits to a
    /// representation.
    pub fn fragment_len(body_len: usize) -> usize {
        let bytes = HEADER_LEN + body_len + TAG_LEN;
        // Unpadded base64: three bytes per four characters, and a trailing
        // group of one or two bytes costs two or three characters rather than
        // being padded out to four.
        bytes / 3 * 4
            + match bytes % 3 {
                0 => 0,
                1 => 2,
                _ => 3,
            }
    }

    pub fn to_fragment(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.to_bytes())
    }

    pub fn from_fragment(fragment: &str) -> Result<Self, FragmentError> {
        let bytes = URL_SAFE_NO_PAD
            .decode(fragment)
            .map_err(|_| FragmentError::NotBase64)?;
        Self::from_bytes(&bytes)
    }
}
