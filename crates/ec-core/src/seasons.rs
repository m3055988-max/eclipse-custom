//! Seasons and how the active one is chosen.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl Season {
    /// Meteorological season for a month (1–12), northern hemisphere.
    pub fn for_month(month: u32) -> Season {
        match month {
            12 | 1 | 2 => Season::Winter,
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            _ => Season::Autumn,
        }
    }
}

/// The user's choice: follow the calendar or pin a season.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeasonChoice {
    #[default]
    Auto,
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl SeasonChoice {
    /// Resolves the choice for the given month (1–12).
    pub fn resolve(self, month: u32) -> Season {
        match self {
            SeasonChoice::Auto => Season::for_month(month),
            SeasonChoice::Winter => Season::Winter,
            SeasonChoice::Spring => Season::Spring,
            SeasonChoice::Summer => Season::Summer,
            SeasonChoice::Autumn => Season::Autumn,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_map_to_meteorological_seasons() {
        let expected = [
            (1, Season::Winter),
            (2, Season::Winter),
            (3, Season::Spring),
            (5, Season::Spring),
            (6, Season::Summer),
            (8, Season::Summer),
            (9, Season::Autumn),
            (11, Season::Autumn),
            (12, Season::Winter),
        ];
        for (month, season) in expected {
            assert_eq!(Season::for_month(month), season, "month {month}");
        }
    }

    #[test]
    fn auto_follows_calendar_and_manual_is_pinned() {
        assert_eq!(SeasonChoice::Auto.resolve(11), Season::Autumn);
        assert_eq!(SeasonChoice::Auto.resolve(12), Season::Winter);
        assert_eq!(SeasonChoice::Summer.resolve(1), Season::Summer);
    }
}
