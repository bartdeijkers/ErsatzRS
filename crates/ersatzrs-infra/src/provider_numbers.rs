//! Jellyfin and Emby library pages use the web JSON defaults from
//! ErsatzTV.Infrastructure/RefitJson.cs, including quoted integers.
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(untagged)]
enum Integer {
    Number(i32),
    Quoted(String),
}

impl Integer {
    fn decode<E: serde::de::Error>(self) -> Result<i32, E> {
        match self {
            Self::Number(value) => Ok(value),
            Self::Quoted(value) => value
                .parse()
                .map_err(|_| E::custom("invalid provider integer")),
        }
    }
}

pub(super) fn count<'de, D: Deserializer<'de>>(input: D) -> Result<i32, D::Error> {
    Integer::deserialize(input)?.decode()
}

pub(super) fn year<'de, D: Deserializer<'de>>(input: D) -> Result<Option<i32>, D::Error> {
    Option::<Integer>::deserialize(input)?
        .map(Integer::decode)
        .transpose()
}
