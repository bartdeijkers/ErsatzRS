//! UI display names from Unicode CLDR 48. Regenerate with
//! `node scripts/generate-media-language-names.mjs`. Persisted media codes and
//! the repository's English metadata vocabulary are independent of these labels.
use std::collections::HashMap;
use std::sync::LazyLock;

use super::i18n::UiLanguage;

type Labels = HashMap<&'static str, &'static str>;

static BY_LOCALE: LazyLock<HashMap<&'static str, Labels>> = LazyLock::new(|| {
    let mut rows = include_str!("languages/media/names.tsv").lines();
    let locales: Vec<_> = rows
        .next()
        .expect("language catalog header")
        .split('\t')
        .collect();
    let mut result = HashMap::new();
    for row in rows {
        let mut fields = row.split('\t');
        let codes = fields.next().expect("ISO language codes");
        for (locale, label) in locales.iter().copied().zip(fields) {
            if !label.is_empty() {
                let labels = result.entry(locale).or_insert_with(Labels::new);
                for code in codes.split('|') {
                    labels.insert(code, label);
                }
            }
        }
    }
    result
});

pub(super) fn display_name(language: UiLanguage, code: &str) -> Option<&'static str> {
    let labels = BY_LOCALE.get(language.code())?;
    let code = code.trim();
    labels
        .get(code)
        .or_else(|| labels.get(code.to_ascii_lowercase().as_str()))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::languages::LANGUAGES;

    #[test]
    fn every_playback_option_has_a_name_in_each_translated_culture() {
        let options = ersatzrs_core::language_codes::playback_language_options();
        for definition in LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            if language == UiLanguage::English {
                continue;
            }
            for (code, _) in &options {
                assert!(
                    display_name(language, code).is_some(),
                    "{}: {code}",
                    language.code()
                );
            }
        }
        assert_eq!(display_name(UiLanguage::Dutch, " FRA "), Some("Frans"));
        assert_eq!(display_name(UiLanguage::Dutch, "zz-test"), None);
    }
}
