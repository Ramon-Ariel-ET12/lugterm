//! Stable, strongly typed domain identifiers shared with plugins.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

macro_rules! identifier {
    ($(#[$meta:meta])* $name:ident, $prefix:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(u64);

        impl $name {
            /// Wraps a raw numeric identifier.
            pub const fn from_raw(raw: u64) -> Self {
                Self(raw)
            }

            /// Returns the raw numeric identifier.
            pub const fn raw(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }

        impl FromStr for $name {
            type Err = IdParseError;

            fn from_str(input: &str) -> Result<Self, Self::Err> {
                let digits = input
                    .strip_prefix($prefix)
                    .ok_or(IdParseError::InvalidPrefix { prefix: $prefix })?;
                let raw = digits
                    .parse::<u64>()
                    .map_err(|_| IdParseError::InvalidNumber)?;
                Ok(Self(raw))
            }
        }
    };
}

identifier!(
    /// Stable identifier for a session.
    SessionId,
    "s"
);
identifier!(
    /// Stable identifier for a window.
    WindowId,
    "w"
);
identifier!(
    /// Stable identifier for a pane.
    PaneId,
    "p"
);

/// Error returned when parsing an identifier string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdParseError {
    /// The string did not start with the identifier's prefix.
    InvalidPrefix {
        /// Expected prefix (for example `"s"`, `"w"`, or `"p"`).
        prefix: &'static str,
    },
    /// The numeric part was missing or not a valid unsigned integer.
    InvalidNumber,
}

impl fmt::Display for IdParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrefix { prefix } => {
                write!(f, "identifier must start with '{prefix}'")
            }
            Self::InvalidNumber => f.write_str("identifier has an invalid numeric part"),
        }
    }
}

impl std::error::Error for IdParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_text() {
        let session = SessionId::from_raw(3);
        let window = WindowId::from_raw(12);
        let pane = PaneId::from_raw(0);

        assert_eq!(session.to_string(), "s3");
        assert_eq!(window.to_string(), "w12");
        assert_eq!(pane.to_string(), "p0");

        assert_eq!("s3".parse::<SessionId>(), Ok(session));
        assert_eq!("w12".parse::<WindowId>(), Ok(window));
        assert_eq!("p0".parse::<PaneId>(), Ok(pane));
    }

    #[test]
    fn parse_rejects_wrong_prefix() {
        assert_eq!(
            "x1".parse::<SessionId>(),
            Err(IdParseError::InvalidPrefix { prefix: "s" })
        );
        assert_eq!(
            "s1".parse::<PaneId>(),
            Err(IdParseError::InvalidPrefix { prefix: "p" })
        );
    }

    #[test]
    fn parse_rejects_non_numeric_or_empty_suffix() {
        assert_eq!("s".parse::<SessionId>(), Err(IdParseError::InvalidNumber));
        assert_eq!(
            "sabc".parse::<SessionId>(),
            Err(IdParseError::InvalidNumber)
        );
        assert_eq!("s-1".parse::<SessionId>(), Err(IdParseError::InvalidNumber));
    }

    #[test]
    fn ids_serialize_as_raw_numbers() {
        let json = serde_json::to_string(&PaneId::from_raw(7)).unwrap();
        assert_eq!(json, "7");
        let decoded: PaneId = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, PaneId::from_raw(7));
    }
}
