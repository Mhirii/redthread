use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// How Redthread looks for one person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Casebook,
    Clean,
    Detective,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::Casebook, Self::Clean, Self::Detective];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Casebook => "casebook",
            Self::Clean => "clean",
            Self::Detective => "detective",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a theme must be casebook, clean or detective")]
pub struct UnknownTheme;

impl FromStr for Theme {
    type Err = UnknownTheme;

    fn from_str(text: &str) -> Result<Self, UnknownTheme> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.as_str() == text)
            .ok_or(UnknownTheme)
    }
}

#[cfg(test)]
mod tests {
    use super::Theme;

    #[test]
    fn themes_are_read_as_they_are_written() {
        for theme in Theme::ALL {
            assert_eq!(theme.as_str().parse(), Ok(theme));
        }
        assert!("light".parse::<Theme>().is_err());
    }
}
