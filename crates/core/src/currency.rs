//! Which currency the axis is denominated in.
//!
//! The protocol compares numbers and has no opinion about what they mean. The
//! currency exists so that both sides read the same figures the same way: the
//! asker picks one, it travels on the invite, and the answerer's picker shows
//! it. Nothing about the comparison changes.
//!
//! The list is deliberately short, and limited to currencies for which the
//! axis' own bounds are sensible salaries. A currency two orders of magnitude
//! away would need different bounds, and bounds that varied per round would
//! disclose far more than the currency does: picking between a handful of
//! ranges tells a reader roughly what the asker earns, which is the one thing
//! the protocol is for.

/// A currency the axis can be read in.
///
/// The tag is the wire representation and is stable, so it is written out
/// rather than derived from the order of the variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Currency {
    #[default]
    Gbp,
    Usd,
    Eur,
    Chf,
    Cad,
    Aud,
    Nzd,
    Sgd,
}

impl Currency {
    pub const ALL: [Currency; 8] = [
        Currency::Gbp,
        Currency::Usd,
        Currency::Eur,
        Currency::Chf,
        Currency::Cad,
        Currency::Aud,
        Currency::Nzd,
        Currency::Sgd,
    ];

    pub fn tag(self) -> u8 {
        match self {
            Currency::Gbp => 1,
            Currency::Usd => 2,
            Currency::Eur => 3,
            Currency::Chf => 4,
            Currency::Cad => 5,
            Currency::Aud => 6,
            Currency::Nzd => 7,
            Currency::Sgd => 8,
        }
    }

    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|currency| currency.tag() == tag)
    }

    /// The ISO code. The page turns this into a symbol and a flag; which glyph
    /// to draw is presentation and does not belong in the protocol.
    pub fn code(self) -> &'static str {
        match self {
            Currency::Gbp => "GBP",
            Currency::Usd => "USD",
            Currency::Eur => "EUR",
            Currency::Chf => "CHF",
            Currency::Cad => "CAD",
            Currency::Aud => "AUD",
            Currency::Nzd => "NZD",
            Currency::Sgd => "SGD",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.code() == code)
    }
}
