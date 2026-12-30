//! Form updates and no-script controls shared by Classic and Block item editors.

use std::fmt::Write as _;

use crate::admin::server_fns::schedules::SmartShuffleForm;

pub(super) fn apply_smart_shuffle_preset(form: &mut SmartShuffleForm, preset: &str) {
    preset.clone_into(&mut form.preset);
    match preset {
        "light" => {
            form.after_items = 2;
            form.after_duration_minutes = 0;
            form.rules = ["artist", "show", "content_parent"]
                .into_iter()
                .map(str::to_owned)
                .collect();
        }
        "balanced" => {
            form.after_items = 4;
            form.after_duration_minutes = 30;
            form.rules = [
                "artist",
                "show",
                "season",
                "content_parent",
                "collection",
                "tag",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
        }
        "off" => {
            form.after_items = 0;
            form.after_duration_minutes = 0;
            form.rules.clear();
            form.filter_rules.clear();
        }
        _ => {}
    }
}

pub(super) fn set_smart_shuffle_rule(form: &mut SmartShuffleForm, rule: &str, checked: bool) {
    form.rules.retain(|value| value != rule);
    if checked {
        form.rules.push(rule.to_owned());
    }
    "custom".clone_into(&mut form.preset);
    form.inherited_legacy = false;
}

pub(super) fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn select_html(
    class: &'static str,
    name: &str,
    selected: i32,
    options: &[(i32, &'static str)],
) -> String {
    let options = options
        .iter()
        .fold(String::new(), |mut html, (value, label)| {
            let selected_attr = if *value == selected { " selected" } else { "" };
            let _ = write!(
                html,
                r#"<option value="{}"{}>{}</option>"#,
                value,
                selected_attr,
                escape_html(label)
            );
            html
        });
    format!(
        r#"<select class="{}" name="{}">{}</select>"#,
        class,
        escape_html(name),
        options
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_keep_manual_filters_until_switched_off() {
        let mut form = SmartShuffleForm {
            filter_rules: "filter".to_owned(),
            include_filler: true,
            ..SmartShuffleForm::default()
        };
        apply_smart_shuffle_preset(&mut form, "light");
        assert_eq!((form.after_items, form.after_duration_minutes), (2, 0));
        assert_eq!(form.rules, ["artist", "show", "content_parent"]);

        apply_smart_shuffle_preset(&mut form, "balanced");
        assert_eq!((form.after_items, form.after_duration_minutes), (4, 30));
        assert_eq!(
            form.rules,
            [
                "artist",
                "show",
                "season",
                "content_parent",
                "collection",
                "tag"
            ]
        );
        assert_eq!(form.filter_rules, "filter");

        let balanced = form.clone();
        for preset in ["custom", "named:42"] {
            apply_smart_shuffle_preset(&mut form, preset);
            assert_eq!(
                form,
                SmartShuffleForm {
                    preset: preset.to_owned(),
                    ..balanced.clone()
                }
            );
        }

        apply_smart_shuffle_preset(&mut form, "off");
        assert_eq!((form.after_items, form.after_duration_minutes), (0, 0));
        assert!(form.rules.is_empty() && form.filter_rules.is_empty());
        assert!(form.include_filler);
    }

    #[test]
    fn editing_rules_overrides_inherited_policy_without_duplicates() {
        let mut form = SmartShuffleForm {
            inherited_legacy: true,
            ..SmartShuffleForm::default()
        };
        apply_smart_shuffle_preset(&mut form, "light");
        set_smart_shuffle_rule(&mut form, "artist", true);
        assert_eq!(form.preset, "custom");
        assert!(!form.inherited_legacy);
        assert_eq!(form.rules, ["show", "content_parent", "artist"]);
        set_smart_shuffle_rule(&mut form, "show", false);
        assert_eq!(form.rules, ["content_parent", "artist"]);
    }

    #[test]
    fn fallback_select_preserves_class_order_selection_and_escaping() {
        let html = select_html("editor", r#"name"&"#, 2, &[(3, "A & B"), (2, "<label>")]);
        assert_eq!(
            html,
            concat!(
                r#"<select class="editor" name="name&quot;&amp;">"#,
                r#"<option value="3">A &amp; B</option>"#,
                r#"<option value="2" selected>&lt;label&gt;</option></select>"#,
            )
        );
    }
}
