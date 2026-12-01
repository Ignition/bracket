//! Who is asking, and who is answering.
//!
//! A name here is a label, not a credential. Friends hold no durable identity
//! by design, so nothing authenticates these: whoever has an invite link can
//! answer under any name they like. The names exist because attribution is the
//! point of the exercise, and "a friend values you above yourself" is not a
//! conversation you can follow up on. Anything shown to a user has to say that
//! the label is unproven.

/// Names are bounded so a long one cannot push a link past what a chat app
/// carries. Generous enough for a full name in any script.
pub const MAX_NAME_BYTES: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Party(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyError {
    Empty,
    TooLong {
        bytes: usize,
    },
    /// Control characters, which would let a name forge structure in whatever
    /// displays it.
    Unprintable,
}

impl Party {
    pub fn new(name: &str) -> Result<Self, PartyError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(PartyError::Empty);
        }
        if trimmed.len() > MAX_NAME_BYTES {
            return Err(PartyError::TooLong {
                bytes: trimmed.len(),
            });
        }
        if trimmed.chars().any(|character| character.is_control()) {
            return Err(PartyError::Unprintable);
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Length-prefixed, because two names sit side by side in a payload and the
    /// reader needs to know where the first ends.
    pub(crate) fn write_into(&self, out: &mut Vec<u8>) {
        out.push(self.0.len() as u8);
        out.extend_from_slice(self.0.as_bytes());
    }

    /// Reads one name, returning it and the bytes that follow.
    pub(crate) fn read_from(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let (&length, rest) = bytes.split_first()?;
        let length = usize::from(length);
        if length > MAX_NAME_BYTES || rest.len() < length {
            return None;
        }
        let (name, tail) = rest.split_at(length);
        let name = core::str::from_utf8(name).ok()?;
        // Re-validate rather than trusting the wire: these bytes came from
        // whoever built the payload, not from our own constructor.
        Some((Self::new(name).ok()?, tail))
    }

    pub(crate) fn wire_len(&self) -> usize {
        1 + self.0.len()
    }
}
