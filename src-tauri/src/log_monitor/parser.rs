use std::path::PathBuf;
use std::sync::OnceLock;

use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use regex::Regex;

/// Parsed screenshot event extracted from a VRChat log line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenshotEvent {
    pub timestamp_utc: DateTime<Utc>,
    pub local_path: PathBuf,
    pub raw_line: String,
}

/// Utility responsible for parsing VRChat log lines into structured events.
#[derive(Debug, Default)]
pub struct ScreenshotParser;

impl ScreenshotParser {
    pub fn new() -> Self {
        Self
    }

    pub fn parse_line(&self, line: &str) -> Option<ScreenshotEvent> {
        let regex = screenshot_regex();
        let captures = regex.captures(line.trim_end())?;

        let date_str = captures.name("date")?.as_str();
        let time_str = captures.name("time")?.as_str();
        let path_str = captures.name("path")?.as_str().trim();

        let date = NaiveDate::parse_from_str(date_str, "%Y.%m.%d").ok()?;
        let time = NaiveTime::parse_from_str(time_str, "%H:%M:%S").ok()?;
        let naive_datetime = date.and_time(time);
        let local_dt = Local.from_local_datetime(&naive_datetime).single()?;

        Some(ScreenshotEvent {
            timestamp_utc: local_dt.with_timezone(&Utc),
            local_path: PathBuf::from(path_str),
            raw_line: line.trim_end().to_owned(),
        })
    }
}

fn screenshot_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
    Regex::new(r"^(?P<date>\d{4}\.\d{2}\.\d{2})\s+(?P<time>\d{2}:\d{2}:\d{2})\s+[A-Za-z]+\s+-\s+\[[^\]]+\]\s+Took screenshot to:\s+(?P<path>.+)$").expect("valid screenshot regex")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    #[test]
    fn parses_valid_screenshot_line() {
        let parser = ScreenshotParser::new();
        let line = "2025.11.08 15:27:23 Debug      -  [VRC Camera] Took screenshot to: C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_2025-11-08_15-27-23.349_2560x1440.png";
        let event = parser.parse_line(line).expect("should parse");

        assert_eq!(
            event.local_path,
            PathBuf::from(
                "C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_2025-11-08_15-27-23.349_2560x1440.png",
            )
        );

        let expected_local = Local
            .with_ymd_and_hms(2025, 11, 8, 15, 27, 23)
            .single()
            .unwrap();
        assert_eq!(event.timestamp_utc, expected_local.with_timezone(&Utc));
        assert_eq!(event.raw_line, line);
    }

    #[test]
    fn parses_legacy_vrchat_photographer_line() {
        let parser = ScreenshotParser::new();
        let line = "2024.11.10 12:34:56 Log        -  [VRChatPhotographer] Took screenshot to: C:/VRChat/VRChat_2024-11-10_12-34-56.123.png";
        let event = parser.parse_line(line).expect("should parse");
        assert_eq!(
            event.local_path,
            PathBuf::from("C:/VRChat/VRChat_2024-11-10_12-34-56.123.png"),
        );
    }

    #[test]
    fn ignores_non_matching_line() {
        let parser = ScreenshotParser::new();
        assert!(parser.parse_line("Random log line").is_none());
    }
}
