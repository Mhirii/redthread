use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Writes 128 bits the way UUIDs are written. The `uuid` crate declares dependencies that do I/O,
/// which this crate must not reach.
pub(crate) fn write_id(value: u128, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let hex = format!("{value:032x}");
    let (a, b, c, d, e) = (
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    );
    write!(f, "{a}-{b}-{c}-{d}-{e}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("this isn't an ID")]
pub struct NotAnId;

pub(crate) fn read_id(text: &str) -> Result<u128, NotAnId> {
    let hyphen = |at: usize| matches!(at, 8 | 13 | 18 | 23);
    let mut value = 0;
    for (at, letter) in text.chars().enumerate() {
        if hyphen(at) {
            if letter != '-' {
                return Err(NotAnId);
            }
        } else {
            let digit = letter.to_digit(16).ok_or(NotAnId)?;
            // Text that is too long only pushes digits out, and is refused below.
            value = (value << 4) | u128::from(digit);
        }
    }
    if text.len() == 36 {
        Ok(value)
    } else {
        Err(NotAnId)
    }
}

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[cfg_attr(test, derive(ts_rs::TS))]
        #[cfg_attr(test, ts(type = "string"))]
        pub struct $name(pub u128);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                $crate::access::write_id(self.0, f)
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                $crate::access::write_id(self.0, f)
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::access::NotAnId;

            fn from_str(text: &str) -> Result<Self, $crate::access::NotAnId> {
                $crate::access::read_id(text).map(Self)
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as serde::Deserialize>::deserialize(deserializer)?;
                text.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}
pub(crate) use id;

id!(UserId);
id!(SessionId);
id!(TokenId);
id!(WorkspaceId);
id!(ProjectId);

/// What someone may do in a workspace or a project. Each role includes the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    View,
    Edit,
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Edit => "edit",
            Self::Admin => "admin",
        }
    }

    pub fn includes(self, needed: Role) -> bool {
        self >= needed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the role must be view, edit or admin")]
pub struct UnknownRole;

impl FromStr for Role {
    type Err = UnknownRole;

    fn from_str(text: &str) -> Result<Self, UnknownRole> {
        match text {
            "view" => Ok(Self::View),
            "edit" => Ok(Self::Edit),
            "admin" => Ok(Self::Admin),
            _ => Err(UnknownRole),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Role::{Admin, Edit, View};

    #[test]
    fn a_role_includes_the_lower_ones_only() {
        let allowed = |role: super::Role| [View, Edit, Admin].map(|needed| role.includes(needed));
        assert_eq!(allowed(View), [true, false, false]);
        assert_eq!(allowed(Edit), [true, true, false]);
        assert_eq!(allowed(Admin), [true, true, true]);
    }

    #[test]
    fn ids_read_back_as_written() {
        let text = "00112233-4455-6677-8899-aabbccddeeff";
        let id: super::UserId = text.parse().unwrap();
        assert_eq!(id, super::UserId(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff));
        assert_eq!(id.to_string(), text);
        for wrong in [
            "",
            "00112233445566778899aabbccddeeff",
            "00112233-4455-6677-8899-aabbccddeef",
            "00112233-4455-6677-8899-aabbccddeeff0",
            "0011223g-4455-6677-8899-aabbccddeeff",
        ] {
            assert!(wrong.parse::<super::UserId>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn roles_read_back_as_written() {
        for role in [View, Edit, Admin] {
            assert_eq!(role.as_str().parse(), Ok(role));
        }
        assert!("owner".parse::<super::Role>().is_err());
    }
}
