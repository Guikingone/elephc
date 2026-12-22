//! Purpose:
//! The tzdb abbreviation table the synthetic `DateTimeZone` helpers embed.
//!
//! Called from:
//! - `crate::types::checker::builtin_types::datetime::zone_parse` builds its runtime table.
//!
//! Key details:
//! - Abbreviations use PHP's fixed tzdb offsets (the first `listAbbreviations()` row), because
//!   PHP parses `CET` as +01:00 even in August.

/// Returns the abbreviation table as `(UPPERCASE, offset_seconds)` in PHP order.
pub(crate) fn abbreviation_offsets() -> Vec<(String, i64)> {
    ABBREVIATIONS_DATA
        .lines()
        .filter_map(|line| {
            let (abbreviation, rows) = line.split_once('\t')?;
            let offset = rows.split(';').next()?.split(':').nth(1)?.parse().ok()?;
            Some((abbreviation.to_ascii_uppercase(), offset))
        })
        .collect()
}

/// The bridge crate's tzdb abbreviation snapshot, in PHP's `listAbbreviations()` order.
const ABBREVIATIONS_DATA: &str =
    include_str!("../crates/elephc-tz/data/abbreviations.data");

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded snapshot parses into php's first row per abbreviation.
    #[test]
    fn abbreviations_carry_phps_first_offset() {
        let table = abbreviation_offsets();
        let offset = |name: &str| table.iter().find(|(a, _)| a == name).map(|(_, o)| *o);
        assert_eq!(offset("CET"), Some(3600));
        assert_eq!(offset("WEST"), Some(3600));
    }
}
