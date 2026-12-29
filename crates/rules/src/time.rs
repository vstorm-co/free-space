/// Seconds since the Unix epoch for text such as `2026-12-28 22:51:09 +0000` or
/// `2026-12-11T19:38:44Z`. Only the day counts, because ages are shown in days.
pub(crate) fn day_of(text: &str) -> Option<i64> {
    let mut parts = text.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil date, with years that start in March.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days =
        era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some((days - 719_468) * 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_day_and_refuses_the_rest() {
        assert_eq!(day_of("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(day_of("2024-02-29 22:51:09 +0000"), Some(1_709_164_800));
        assert_eq!(day_of("2026-12-29"), Some(1_798_502_400));
        for bad in ["(null)", "", "2026-13-01", "yesterday 12"] {
            assert_eq!(day_of(bad), None, "{bad}");
        }
    }
}
