use serde::{Deserialize, Deserializer};

/// Custom deserializer that accepts either a sequence of items or a single item.
///
/// The Last.fm API returns list fields (e.g. `track`, `artist`, `album`) as a JSON array
/// in most cases, but collapses them to a single object when the result contains exactly
/// one item. This most notably happens on the `limit=1` probe request used to discover the
/// total count, when the user is not currently playing anything. This deserializer accepts
/// both shapes and always yields a `Vec`.
pub(crate) fn vec_or_single<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        Many(Vec<T>),
        One(T),
    }

    Ok(match OneOrMany::<T>::deserialize(deserializer)? {
        OneOrMany::Many(items) => items,
        OneOrMany::One(item) => vec![item],
    })
}

/// Custom deserializer that folds empty strings into `None`.
///
/// The Last.fm API returns `""` for absent identifiers and URLs (most commonly
/// missing `MusicBrainz` IDs). This deserializer maps those blanks, as well as
/// JSON `null`, to `None`, so "no value" is represented as `None` rather than an
/// empty string. Combined with `#[serde(default)]`, an absent field also
/// deserializes to `None`.
pub(crate) fn empty_string_as_none<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(value.filter(|s| !s.is_empty()))
}

/// Custom deserializer that accepts both string and numeric u32 values
///
/// The Last.fm API sometimes returns numeric values as strings (e.g., "12345" instead of 12345).
/// This deserializer handles both formats and also removes underscores from string representations.
pub(crate) fn u32_from_str<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrNum {
        String(String),
        Number(u32),
    }

    match StringOrNum::deserialize(deserializer)? {
        StringOrNum::String(s) => s
            .replace('_', "")
            .parse::<u32>()
            .map_err(serde::de::Error::custom),
        StringOrNum::Number(n) => Ok(n),
    }
}

/// Custom deserializer that accepts both string and boolean values
///
/// The Last.fm API returns boolean values as strings ("0"/"1" or "true"/"false").
/// This deserializer converts them to proper Rust boolean values.
pub(crate) fn bool_from_str<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrBool {
        String(String),
        Bool(bool),
    }

    match StringOrBool::deserialize(deserializer)? {
        StringOrBool::String(s) => match s.to_lowercase().as_str() {
            "1" | "true" => Ok(true),
            "0" | "false" => Ok(false),
            _ => Err(serde::de::Error::custom("Invalid boolean value")),
        },
        StringOrBool::Bool(b) => Ok(b),
    }
}

/// Custom deserializer for an optional u64 value that can be a string or a number
///
/// Global play counts and listener counts can be large, so they use `u64`.
/// The values `null` and the empty string give `None`.
pub(crate) fn opt_u64_from_str<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrNum {
        String(String),
        Number(u64),
    }

    Ok(match Option::<StringOrNum>::deserialize(deserializer)? {
        Some(StringOrNum::String(s)) if !s.is_empty() => {
            Some(s.parse::<u64>().map_err(serde::de::Error::custom)?)
        }
        Some(StringOrNum::Number(n)) => Some(n),
        _ => None,
    })
}

/// Like [`bool_from_str`], but `null` and the empty string give `None`.
pub(crate) fn opt_bool_from_str<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrBool {
        String(String),
        Bool(bool),
    }

    Ok(match Option::<StringOrBool>::deserialize(deserializer)? {
        Some(StringOrBool::String(s)) => match s.to_lowercase().as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
        Some(StringOrBool::Bool(b)) => Some(b),
        None => None,
    })
}

/// Custom deserializer that gives the default value when a field is a blank value.
///
/// The Last.fm API returns `""` instead of an object for empty nested lists, such as the
/// tags of an unknown artist. This deserializer reads the value when it has the expected
/// shape and gives `T::default()` for any other shape.
pub(crate) fn default_if_blank<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Shape<T> {
        Value(T),
        Blank(serde::de::IgnoredAny),
    }

    Ok(match Shape::<T>::deserialize(deserializer)? {
        Shape::Value(value) => value,
        Shape::Blank(_) => T::default(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::vec_or_single;
    use serde::Deserialize;

    #[derive(Deserialize, Debug, PartialEq)]
    struct Item {
        name: String,
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Wrapper {
        #[serde(deserialize_with = "vec_or_single")]
        items: Vec<Item>,
    }

    #[test]
    fn vec_or_single_parses_array() {
        let json = r#"{ "items": [{ "name": "a" }, { "name": "b" }] }"#;
        let parsed: Wrapper = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.items.len(), 2);
    }

    #[test]
    fn vec_or_single_parses_single_object() {
        // Last.fm collapses single-element lists to a bare object (the limit=1 probe quirk).
        let json = r#"{ "items": { "name": "a" } }"#;
        let parsed: Wrapper = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed.items,
            vec![Item {
                name: "a".to_string()
            }]
        );
    }

    #[test]
    fn vec_or_single_parses_empty_array() {
        let json = r#"{ "items": [] }"#;
        let parsed: Wrapper = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.items, Vec::<Item>::new());
    }
}
