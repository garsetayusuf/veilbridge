use std::fmt;
use std::str::FromStr;

use crate::error::Error;

/// What the model sees and where the original may ever go. The class is
/// fixed when the value is first tokenized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueClass {
    /// Private keys, signing secrets: restored nowhere. The model sees `<VB:REDACTED:...>`.
    Redact,
    /// API keys, database URLs: restored only inside broker sinks. The model sees `<S3>`.
    UseOnly,
    /// Emails, names, phone numbers: restored in broker sinks and, by policy, in
    /// user-facing display. The model sees a format-valid stand-in or `<E1>`.
    Reversible,
}

impl ValueClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ValueClass::Redact => "redact",
            ValueClass::UseOnly => "use_only",
            ValueClass::Reversible => "reversible",
        }
    }

    /// The letter of the session alias, or `None` for a class that never gets one.
    pub(crate) fn alias_letter(self) -> Option<char> {
        match self {
            ValueClass::Redact => None,
            ValueClass::UseOnly => Some('S'),
            ValueClass::Reversible => Some('E'),
        }
    }
}

impl FromStr for ValueClass {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        match s {
            "redact" => Ok(ValueClass::Redact),
            "use_only" => Ok(ValueClass::UseOnly),
            "reversible" => Ok(ValueClass::Reversible),
            other => Err(Error::Corrupt(format!("unknown value class {other:?}"))),
        }
    }
}

/// A 128-bit random token ID. It carries no information about the value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenId(pub [u8; 16]);

impl TokenId {
    pub fn random() -> TokenId {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).expect("OS random source unavailable");
        TokenId(b)
    }
}

impl fmt::Display for TokenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex::encode(self.0))
    }
}

impl fmt::Debug for TokenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TokenId({})", hex::encode(self.0))
    }
}

impl FromStr for TokenId {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bytes = hex::decode(s).map_err(|_| Error::NotFound)?;
        let arr: [u8; 16] = bytes.try_into().map_err(|_| Error::NotFound)?;
        Ok(TokenId(arr))
    }
}
