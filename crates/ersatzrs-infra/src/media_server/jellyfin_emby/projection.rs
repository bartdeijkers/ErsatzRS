//! Common projection rules for the two providers' person and chapter fields.

use ersatzrs_domain::MediaChapter;
use ersatzrs_time::Duration;

pub(crate) struct PersonCredit<'a> {
    pub(crate) person_type: Option<&'a str>,
    pub(crate) name: Option<&'a str>,
    pub(crate) role: Option<&'a str>,
}

impl PersonCredit<'_> {
    fn has_type(&self, person_type: &str) -> bool {
        self.person_type
            .is_some_and(|value| value.eq_ignore_ascii_case(person_type))
    }

    fn nonempty_name(&self) -> Option<String> {
        self.name
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
    }
}

pub(crate) fn project_actors<'a, Actor>(
    people: impl Iterator<Item = PersonCredit<'a>>,
    actor: impl Fn(String, Option<String>, Option<i32>) -> Actor,
) -> Vec<Actor> {
    people
        .filter(|person| person.has_type("Actor"))
        // Empty actor names still occupy a position in the provider's cast order.
        .enumerate()
        .filter_map(|(idx, person)| {
            let name = person.nonempty_name()?;
            let role = person.role.filter(|role| !role.trim().is_empty()).map(str::to_owned);
            Some(actor(name, role, Some(i32::try_from(idx).unwrap_or(i32::MAX))))
        })
        .collect()
}

pub(crate) fn project_person_names<'a>(
    people: impl Iterator<Item = PersonCredit<'a>>,
    person_type: &str,
) -> Vec<String> {
    people
        .filter(|person| person.has_type(person_type))
        .filter_map(|person| person.nonempty_name())
        .collect()
}

pub(crate) fn project_chapters(
    chapters: impl Iterator<Item = (i64, Option<String>)>,
    duration: Duration,
) -> Vec<MediaChapter> {
    let mut chapters: Vec<MediaChapter> = chapters
        .map(|(start_position_ticks, name)| MediaChapter {
            title: name.unwrap_or_default(),
            start_time: Duration::nanoseconds(start_position_ticks * 100),
            ..MediaChapter::default()
        })
        .collect();
    chapters.sort_by_key(|chapter| chapter.start_time);
    for index in 0..chapters.len() {
        chapters[index].chapter_id = i64::try_from(index).unwrap_or_default();
        chapters[index].end_time = chapters
            .get(index + 1)
            .map_or(duration, |next| next.start_time);
    }
    chapters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_preserve_cast_gaps_whitespace_and_repeated_names() {
        let people = [
            ("aCtOr", " ", None),
            ("Director", " Jo ", None),
            ("Actor", " Lee ", Some("  ")),
            ("Writer", " ", None),
            ("Actor", "Lee", Some(" Sam ")),
            ("director", " Jo ", None),
        ]
        .into_iter()
        .map(|(person_type, name, role)| PersonCredit {
            person_type: Some(person_type),
            name: Some(name),
            role,
        });

        assert_eq!(
            project_actors(people.clone(), |name, role, order| (name, role, order)),
            [
                (" Lee ".to_owned(), None, Some(1)),
                ("Lee".to_owned(), Some(" Sam ".to_owned()), Some(2)),
            ]
        );
        assert_eq!(
            project_person_names(people.clone(), "Director"),
            [" Jo ", " Jo "]
        );
        assert!(project_person_names(people, "Writer").is_empty());
    }

    #[test]
    fn chapters_keep_equal_start_order_and_end_at_next_start_or_duration() {
        let chapters = project_chapters(
            [
                (25, Some("Last".to_owned())),
                (10, None),
                (10, Some("Second".to_owned())),
            ]
            .into_iter(),
            Duration::nanoseconds(3000),
        );
        assert_eq!(chapters.len(), 3);
        for (chapter, (id, title, start, end)) in chapters.iter().zip([
            (0, "", 1000, 1000),
            (1, "Second", 1000, 2500),
            (2, "Last", 2500, 3000),
        ]) {
            assert_eq!(chapter.chapter_id, id);
            assert_eq!(chapter.title, title);
            assert_eq!(chapter.start_time, Duration::nanoseconds(start));
            assert_eq!(chapter.end_time, Duration::nanoseconds(end));
        }
    }
}
