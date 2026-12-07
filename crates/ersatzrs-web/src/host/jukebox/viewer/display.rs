//! Viewer-facing title text. Library metadata stays unchanged.

const NOISE: &[&str] = &[
    "official",
    "officiel",
    "officiale",
    "oficial",
    "music",
    "musik",
    "musique",
    "video",
    "videoclip",
    "clip",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "uhd",
    "1080p",
    "720p",
    "remastered",
    "remaster",
];
const MEDIUM: &[&str] = &[
    "video",
    "videoclip",
    "clip",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
];

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Words that only label the upload, such as "Official HD Video".
fn is_label(text: &str) -> bool {
    let mut any_medium = false;
    let mut any = false;
    for word in words(text) {
        any = true;
        if !NOISE.contains(&word.as_str()) {
            return false;
        }
        any_medium |= MEDIUM.contains(&word.as_str());
    }
    any && any_medium
}

fn strip_artist<'a>(title: &'a str, artist: &str) -> &'a str {
    let artist = artist.trim();
    if artist.is_empty() || title.len() <= artist.len() {
        return title;
    }
    if !title.is_char_boundary(artist.len()) {
        return title;
    }
    let (head, tail) = title.split_at(artist.len());
    if head.to_lowercase() != artist.to_lowercase() {
        return title;
    }
    let tail = tail.trim_start();
    for dash in ["-", "–", "—", ":"] {
        if let Some(rest) = tail.strip_prefix(dash) {
            let rest = rest.trim_start();
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    title
}

fn strip_bracketed_labels(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[start + 1..].find(close) else {
            break;
        };
        let inner = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        if !is_label(inner) {
            out.push_str(&rest[start..start + len + 2]);
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

fn strip_trailing_label(title: &str) -> &str {
    // Remove the longest run of label words at the end, keeping at least one word.
    let mut cut = title.len();
    let mut best = title.len();
    while let Some(space) = title[..cut].trim_end().rfind(char::is_whitespace) {
        let tail = &title[space..];
        if is_label(tail) {
            best = space;
        } else if words(tail).any(|w| !NOISE.contains(&w.as_str())) {
            break;
        }
        cut = space;
    }
    let kept = title[..best].trim_end_matches([' ', '-', '–', '—', '|', ':']);
    if words(kept).any(|w| !NOISE.contains(&w.as_str())) {
        kept
    } else {
        title
    }
}

/// Title as a viewer should read it: no repeated artist and no upload labels.
pub(super) fn display_title(title: &str, artist: &str) -> String {
    let original = title.trim();
    let without_artist = strip_artist(original, artist);
    let unbracketed = strip_bracketed_labels(without_artist);
    let collapsed = unbracketed.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = strip_trailing_label(&collapsed).trim().to_owned();
    if cleaned.is_empty() {
        original.to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::display_title;

    #[test]
    fn removes_upload_labels_and_a_repeated_artist() {
        for (title, artist, expected) in [
            (
                "What's Up (Official Music Video)",
                "4 non blondes",
                "What's Up",
            ),
            (
                "Angry Chair (Official HD Video)",
                "Alice in Chains",
                "Angry Chair",
            ),
            (
                "Alanis Morissette - Ironic Official 4K Music Video",
                "Alanis Morissette",
                "Ironic",
            ),
            (
                "Alanis Morissette - Ironic Official 4K Music Video",
                "Alanis Morisette",
                "Alanis Morissette - Ironic",
            ),
            ("Check My Brain", "Alice in Chains", "Check My Brain"),
            ("Hold On [Official Video]", "Alabama Shakes", "Hold On"),
            (
                "Video Killed the Radio Star",
                "The Buggles",
                "Video Killed the Radio Star",
            ),
            (
                "Heart (Live at Wembley)",
                "Queen",
                "Heart (Live at Wembley)",
            ),
            ("Official Video", "Someone", "Official Video"),
            ("B", "", "B"),
            ("Queen", "Queen", "Queen"),
        ] {
            assert_eq!(display_title(title, artist), expected, "{title}");
        }
    }
}
