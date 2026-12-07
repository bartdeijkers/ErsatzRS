//! Operator-authored ticker text: title clean-up rules and recurring messages.
//!
//! Both are configured with `; Jukebox…:` comment directives in the editable
//! ticker template, next to `JukeboxLabel` and `JukeboxSpeed`.
use std::borrow::Cow;

use ersatzrs_core::repositories::{RepositoryError, Result};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

const MAX_RULES: usize = 32;
const MAX_PATTERN: usize = 512;
const MAX_MESSAGES: usize = 20;
const MAX_MESSAGE: usize = 200;
/// Repeating a short catalogue keeps the cadence even across the loop point,
/// but never materializes more than this many labels per cycle.
pub(super) const MAX_LABELS: usize = 4000;

/// Every line starting with `; {name}:` in source order.
pub(super) fn directives<'a>(source: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    source.lines().filter_map(move |line| {
        line.trim()
            .strip_prefix("; ")?
            .strip_prefix(name)?
            .strip_prefix(':')
            .map(str::trim)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleRuleConfig {
    pattern: String,
    #[serde(default)]
    replacement: String,
}

/// `; JukeboxTitleReplace: {"pattern":"…","replacement":"…"}` rules, applied
/// in order to the displayed song title before it is formatted and measured.
#[derive(Default)]
pub(super) struct TitleRules(Vec<(Regex, String)>);

impl TitleRules {
    pub fn parse(source: &str) -> Result<Self> {
        let mut rules = Vec::new();
        for value in directives(source, "JukeboxTitleReplace") {
            let invalid = |detail: &str| {
                RepositoryError::unavailable(
                    "jukebox ticker",
                    format!("invalid JukeboxTitleReplace rule: {detail}"),
                )
            };
            if rules.len() == MAX_RULES {
                return Err(invalid("at most 32 rules are allowed"));
            }
            let rule: TitleRuleConfig = serde_json::from_str(value)
                .map_err(|_| invalid("expected {\"pattern\":\"…\",\"replacement\":\"…\"}"))?;
            if rule.pattern.is_empty() || rule.pattern.len() > MAX_PATTERN {
                return Err(invalid("the pattern must have 1 to 512 characters"));
            }
            if rule.replacement.chars().count() > MAX_MESSAGE {
                return Err(invalid("the replacement must have at most 200 characters"));
            }
            // The regex crate matches in linear time; also bound compiled size.
            let regex = RegexBuilder::new(&rule.pattern)
                .size_limit(1 << 20)
                .build()
                .map_err(|error| invalid(&error.to_string()))?;
            rules.push((regex, rule.replacement));
        }
        Ok(Self(rules))
    }

    pub fn apply<'a>(&self, title: &'a str) -> Cow<'a, str> {
        let mut title = Cow::Borrowed(title);
        for (regex, replacement) in &self.0 {
            if let Cow::Owned(replaced) = regex.replace_all(&title, replacement.as_str()) {
                title = Cow::Owned(replaced);
            }
        }
        match title {
            Cow::Owned(value) => Cow::Owned(value.trim().to_owned()),
            borrowed @ Cow::Borrowed(_) => borrowed,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessagesConfig {
    #[serde(default = "enabled")]
    enabled: bool,
    messages: Vec<String>,
    every_seconds: Option<u32>,
    every_minutes: Option<u32>,
    every_items: Option<u32>,
}

const fn enabled() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cadence {
    /// Approximately every this many centiseconds of catalogue travel.
    Centiseconds(i64),
    /// After every this many song entries.
    Items(usize),
}

/// `; JukeboxMessages: {"messages":["…"],"every_seconds":60}` inserts the
/// messages in turn at boundaries between song titles.
pub(super) struct Messages {
    pub texts: Vec<String>,
    pub cadence: Cadence,
}

impl Messages {
    pub fn parse(source: &str) -> Result<Option<Self>> {
        let Some(value) = directives(source, "JukeboxMessages").next() else {
            return Ok(None);
        };
        let invalid = |detail: &str| {
            RepositoryError::unavailable(
                "jukebox ticker",
                format!("invalid JukeboxMessages setting: {detail}"),
            )
        };
        let config: MessagesConfig = serde_json::from_str(value)
            .map_err(|_| invalid("expected {\"messages\":[\"…\"],\"every_seconds\":60}"))?;
        let cadence = match (config.every_seconds, config.every_minutes, config.every_items) {
            (Some(seconds @ 1..=86_400), None, None) => Cadence::Centiseconds(i64::from(seconds) * 100),
            (None, Some(minutes @ 1..=1440), None) => Cadence::Centiseconds(i64::from(minutes) * 6000),
            (None, None, Some(items @ 1..=999)) => {
                Cadence::Items(usize::try_from(items).unwrap_or(999))
            }
            _ => {
                return Err(invalid(
                    "set exactly one of every_seconds (1–86400), every_minutes (1–1440) or every_items (1–999)",
                ))
            }
        };
        let texts: Vec<String> = config
            .messages
            .iter()
            .map(|m| m.trim().to_owned())
            .collect();
        if texts.is_empty()
            || texts.len() > MAX_MESSAGES
            || texts
                .iter()
                .any(|m| m.is_empty() || m.chars().count() > MAX_MESSAGE)
        {
            return Err(invalid(
                "provide 1 to 20 messages of 1 to 200 characters each",
            ));
        }
        Ok(config.enabled.then_some(Self { texts, cadence }))
    }

    /// Return, for each song position in `durations` (one catalogue pass, in
    /// centiseconds), how many passes to lay out and after which song indexes
    /// of the repeated sequence a message follows.
    pub fn plan(&self, durations: &[i64]) -> (usize, Vec<usize>) {
        let songs = durations.len();
        if songs == 0 {
            return (1, Vec::new());
        }
        let fits = |passes: usize| songs.saturating_mul(passes) <= MAX_LABELS;
        match self.cadence {
            Cadence::Items(every) => {
                // Repeat until the item count divides the cycle, so the loop
                // point does not shorten or lengthen one interval.
                let passes = every / gcd(songs, every);
                let passes = if fits(passes) { passes } else { 1 };
                let total = songs * passes;
                (
                    passes,
                    (1..=total / every.max(1)).map(|n| n * every - 1).collect(),
                )
            }
            Cadence::Centiseconds(interval) => {
                let pass: i64 = durations.iter().sum::<i64>().max(1);
                let mut passes = usize::try_from((interval + pass - 1) / pass)
                    .unwrap_or(1)
                    .max(1);
                if !fits(passes) {
                    passes = (MAX_LABELS / songs).max(1);
                }
                let total = pass * i64::try_from(passes).unwrap_or(1);
                // Spread an integral number of messages evenly over the cycle.
                let count = ((total + interval / 2) / interval).max(1);
                let mut after = Vec::new();
                let mut elapsed = 0;
                let mut next = 1;
                for index in 0..songs * passes {
                    elapsed += durations[index % songs];
                    if next <= count && elapsed * count >= total * next {
                        after.push(index);
                        while next <= count && elapsed * count >= total * next {
                            next += 1;
                        }
                    }
                }
                (passes, after)
            }
        }
    }
}

const fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
