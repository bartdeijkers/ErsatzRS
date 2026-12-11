//! Browser preferences for pagers that have no existing settings-store entry.
#[derive(Clone, Copy)]
pub struct PageSizePreference<'a> {
    name: &'a str,
    path: &'a str,
}

pub const STANDARD_SIZES: [u32; 5] = [10, 25, 50, 100, 0];

impl<'a> PageSizePreference<'a> {
    pub const fn new(name: &'a str, path: &'a str) -> Self {
        Self { name, path }
    }

    pub fn cookie(self, size: u32) -> String {
        format!(
            "ersatzrs_rows_{}={size}; Path={}; Max-Age=31536000; SameSite=Lax",
            self.name, self.path
        )
    }

    /// The page wrapper passes this initial value to both its query and its island.
    pub fn initial(self, default: u32, choices: &[u32]) -> u32 {
        #[cfg(feature = "ssr")]
        {
            use axum::http::{header::COOKIE, request::Parts};
            use leptos::prelude::use_context;

            if let Some(parts) = use_context::<Parts>() {
                let key = format!("ersatzrs_rows_{}", self.name);
                for header in parts.headers.get_all(COOKIE) {
                    if let Some(size) = header.to_str().ok().and_then(|cookies| {
                        cookies
                            .split(';')
                            .filter_map(|pair| pair.trim().split_once('='))
                            .find(|(name, _)| *name == key)
                            .and_then(|(_, value)| valid_size(value, choices))
                    }) {
                        return size;
                    }
                }
            }
        }
        #[cfg(not(feature = "ssr"))]
        let _ = choices;
        default
    }

    pub fn save(self, size: u32) {
        #[cfg(feature = "ssr")]
        {
            use axum::http::header::{HeaderValue, SET_COOKIE};
            use leptos::prelude::use_context;
            if let (Some(response), Ok(value)) = (
                use_context::<leptos_axum::ResponseOptions>(),
                HeaderValue::from_str(&self.cookie(size)),
            ) {
                response.append_header(SET_COOKIE, value);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(document) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok())
            {
                let _ = document.set_cookie(&self.cookie(size));
            }
        }
    }

    pub fn resolve_query(self, value: Option<&str>, remember: bool, default: u32) -> u32 {
        if let Some(size) = value.and_then(|v| valid_size(v, &STANDARD_SIZES)) {
            if remember {
                self.save(size);
            }
            size
        } else {
            self.initial(default, &STANDARD_SIZES)
        }
    }
}

fn valid_size(value: &str, choices: &[u32]) -> Option<u32> {
    value.parse().ok().filter(|n| choices.contains(n))
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use axum::http::{header::COOKIE, Request};
    use leptos::prelude::{provide_context, Owner};

    #[test]
    fn only_supported_sizes_for_the_chosen_overview_are_restored() {
        let request = Request::builder()
            .header(
                COOKIE,
                "ersatzrs_rows_movie=0; ersatzrs_rows_show=25; ersatzrs_rows_artist=999",
            )
            .body(())
            .unwrap();
        Owner::new().with(|| {
            provide_context(request.into_parts().0);
            let movie = PageSizePreference::new("movie", "/media");
            let show = PageSizePreference::new("show", "/media");
            let artist = PageSizePreference::new("artist", "/media");
            assert_eq!(movie.resolve_query(None, false, 50), 0);
            assert_eq!(show.resolve_query(None, false, 50), 25);
            assert_eq!(artist.resolve_query(None, false, 50), 50);
            assert_eq!(movie.resolve_query(Some("10"), false, 50), 10);
            assert_eq!(movie.resolve_query(Some("999"), false, 50), 0);
        });
    }
}
