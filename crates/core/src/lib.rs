//! Band ranges, the ordinal relation between them, and the wire envelope.

mod axis;
mod bit_proof;
mod budget;
mod comparison;
mod currency;
mod elgamal;
mod fragment;
mod party;
mod protocol;

pub use axis::{band_bounds, band_for_pay, PAY_CEILING, PAY_FLOOR};
pub use bit_proof::{BitProof, EncryptedBit};
pub use budget::{
    BIT_PROOF_LEN, CIPHERTEXT_LEN, CURRENCY_LEN, ENCRYPTED_BITS, ENDPOINT_BITS, EPHEMERAL_KEY_LEN,
    INVITE_BODY_LEN, LINK_BUDGET_CHARS, MAX_INVITE_BODY_LEN, MAX_RESPONSE_BODY_LEN, NAME_FIELD_LEN,
    RESPONSE_BODY_LEN,
};
pub use comparison::{BlindedComparison, EncryptedEndpoint};
pub use currency::Currency;
pub use elgamal::{Ciphertext, PublicKey, SecretKey, MAX_PLAINTEXT};
pub use fragment::{Envelope, FragmentError, Leg, RoundId, HEADER_LEN, TAG_LEN};
pub use party::{Party, PartyError, MAX_NAME_BYTES};
pub use protocol::{
    answer, read_invite, InviteView, ProtocolError, Reply, Round, StateError, STATE_VERSION,
};

use core::cmp::Ordering;

/// Bands are numbered `1..=BANDS`, geometrically spaced over the pay axis.
///
/// Bit-decomposed endpoints cost `log2(BANDS)` encrypted bits each, so the
/// count is bounded by what a link can carry rather than by taste: eight bits
/// puts the longest invite around 6,300 characters, and nine would pass 7,100
/// against a budget of 8,000 that chat apps have not been measured against.
///
/// Two hundred and fifty-four, not two hundred and fifty-six: a band is
/// numbered from one and has to fit a `u8`, and leaving one value above the
/// top of the axis is what lets "that band does not exist" be tested at all.
pub const BANDS: u8 = 254;

/// Widest range anyone may submit, in bands.
///
/// Not a privacy measure: capping width was measured not to help against a
/// probing counterparty, because the most informative probe is already narrow.
/// It is there so an answer means something; the full axis is not an answer.
///
/// Seventeen bands of the finer axis span about 1.32x, which is no wider in
/// money than the eight bands of the coarser one it replaces. The cap is a
/// statement about how vague a usable answer may be, so it should not quietly
/// loosen when the resolution changes.
pub const MAX_WIDTH: u8 = 17;

/// A contiguous span of salary bands, inclusive at both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Range {
    lo: u8,
    hi: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    Inverted { lo: u8, hi: u8 },
    OffAxis { band: u8 },
    TooWide { width: u8 },
}

impl Range {
    pub fn new(lo: u8, hi: u8) -> Result<Self, RangeError> {
        for band in [lo, hi] {
            if !(1..=BANDS).contains(&band) {
                return Err(RangeError::OffAxis { band });
            }
        }
        if lo > hi {
            return Err(RangeError::Inverted { lo, hi });
        }
        let width = hi - lo + 1;
        if width > MAX_WIDTH {
            return Err(RangeError::TooWide { width });
        }
        Ok(Self { lo, hi })
    }

    pub fn lo(self) -> u8 {
        self.lo
    }

    pub fn hi(self) -> u8 {
        self.hi
    }

    /// Every admissible range, in ascending order of low endpoint. Small
    /// enough to enumerate, which is what makes the properties in the test
    /// suite exhaustive rather than sampled.
    pub fn all() -> impl Iterator<Item = Range> + Clone {
        (1..=BANDS).flat_map(|lo| {
            let top = BANDS.min(lo.saturating_add(MAX_WIDTH - 1));
            (lo..=top).map(move |hi| Range { lo, hi })
        })
    }

    pub fn width(self) -> u8 {
        self.hi - self.lo + 1
    }

    /// How `theirs` sits relative to `self`. Carries no magnitudes: a range one
    /// band higher and a range ten bands higher both read `Above`.
    ///
    /// Deliberately a second, independent implementation of what
    /// `Comparisons::relation` computes, written against the endpoints rather
    /// than against the four comparisons. The exhaustive agreement test is a
    /// differential check between the two, so collapsing one into the other
    /// would turn that test into a tautology.
    pub fn relation_to(self, theirs: Range) -> Relation {
        if theirs.lo > self.hi {
            return Relation::Above;
        }
        if theirs.hi < self.lo {
            return Relation::Below;
        }
        // Inclusive on both sides, so an identical range lands here rather
        // than in a category of its own.
        if theirs.lo <= self.lo && theirs.hi >= self.hi {
            return Relation::Brackets;
        }
        if theirs.lo >= self.lo && theirs.hi <= self.hi {
            return Relation::Inside;
        }
        if theirs.hi > self.hi {
            Relation::CoversUpper
        } else {
            Relation::CoversLower
        }
    }
}

/// The four three-valued endpoint comparisons from which the relation follows.
///
/// This is the protocol's narrow waist. A verifier computes exactly these four
/// comparisons against an encrypted pair of endpoints and learns nothing else,
/// and the relation is then read off locally. They must be three-valued:
/// collapsing them to booleans loses the less-than/equal distinction that
/// separates a bracketing from an overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comparisons {
    lo_lo: Ordering,
    lo_hi: Ordering,
    hi_lo: Ordering,
    hi_hi: Ordering,
}

impl Comparisons {
    /// Each field compares one of `mine`'s endpoints against one of `theirs`.
    pub fn between(mine: Range, theirs: Range) -> Self {
        Self {
            lo_lo: mine.lo.cmp(&theirs.lo),
            lo_hi: mine.lo.cmp(&theirs.hi),
            hi_lo: mine.hi.cmp(&theirs.lo),
            hi_hi: mine.hi.cmp(&theirs.hi),
        }
    }

    pub fn lo_lo(self) -> Ordering {
        self.lo_lo
    }

    pub fn lo_hi(self) -> Ordering {
        self.lo_hi
    }

    pub fn hi_lo(self) -> Ordering {
        self.hi_lo
    }

    pub fn hi_hi(self) -> Ordering {
        self.hi_hi
    }

    pub fn from_orderings(orderings: [Ordering; 4]) -> Self {
        Self {
            lo_lo: orderings[0],
            lo_hi: orderings[1],
            hi_lo: orderings[2],
            hi_hi: orderings[3],
        }
    }

    /// The same pair of ranges read from the other side.
    ///
    /// Each comparison reverses, and the two cross comparisons trade places,
    /// because "my low against their high" from one side is "my high against
    /// their low" from the other. This is how the asker works out what to tell
    /// the answerer without ever learning the answerer's endpoints.
    pub fn mirrored(self) -> Self {
        Self {
            lo_lo: self.lo_lo.reverse(),
            lo_hi: self.hi_lo.reverse(),
            hi_lo: self.lo_hi.reverse(),
            hi_hi: self.hi_hi.reverse(),
        }
    }

    pub fn relation(self) -> Relation {
        if self.hi_lo == Ordering::Less {
            return Relation::Above;
        }
        if self.lo_hi == Ordering::Greater {
            return Relation::Below;
        }
        if self.lo_lo != Ordering::Less && self.hi_hi != Ordering::Greater {
            return Relation::Brackets;
        }
        if self.lo_lo != Ordering::Greater && self.hi_hi != Ordering::Less {
            return Relation::Inside;
        }
        if self.hi_hi == Ordering::Less {
            Relation::CoversUpper
        } else {
            Relation::CoversLower
        }
    }
}

/// The ordinal relation between two ranges. Six categories, deliberately not
/// seven: identical ranges fold into `Brackets`, so no single party can tell an
/// exact match from a strict bracketing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Relation {
    Above,
    Below,
    Brackets,
    Inside,
    CoversUpper,
    CoversLower,
}

impl Relation {
    pub const ALL: [Relation; 6] = [
        Relation::Above,
        Relation::Below,
        Relation::Brackets,
        Relation::Inside,
        Relation::CoversUpper,
        Relation::CoversLower,
    ];
}
