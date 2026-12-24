//! The file a chapter's English is carried as: one JSON object from the
//! id of a sentence's `<span>` to what that sentence says.
//!
//! Both directions live here rather than beside the halves that use them,
//! because what makes the file readable is that one place decides what it
//! is. The order is the chapter's own rather than the key's: a
//! [`serde_json::Map`] is ordered by key and would put `s10` before `s2`.

use serde::de::{MapAccess, Visitor};
use serde::{Deserializer, Serialize, Serializer};

/// One chapter's English, as the file holds it.
///
/// A map of owned strings, so there is nothing here a serializer can
/// refuse: an empty object is what an empty chapter would be written as,
/// and no chapter with nothing in it is ever asked about.
pub(crate) fn write(englished: &[(String, String)]) -> String {
    serde_json::to_string(&Entries(englished)).unwrap_or_default()
}

/// The pairs a file states, each `None` where it states one this cannot
/// honour - a value that is not a string - so that what was passed over is
/// counted rather than silently absent.
///
/// `None` where the file is not such an object at all.
pub(crate) fn read(json: &str) -> Option<Vec<Option<(String, String)>>> {
    serde_json::Deserializer::from_str(json)
        .deserialize_map(Pairs)
        .ok()
}

struct Entries<'a>(&'a [(String, String)]);

impl Serialize for Entries<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(id, english)| (id, english)))
    }
}

struct Pairs;

impl<'de> Visitor<'de> for Pairs {
    type Value = Vec<Option<(String, String)>>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("an object of sentence ids and what they say in English")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut pairs = Vec::with_capacity(map.size_hint().unwrap_or_default());
        while let Some((id, english)) = map.next_entry::<String, serde_json::Value>()? {
            pairs.push(match english {
                serde_json::Value::String(english) => Some((id, english)),
                _ => None,
            });
        }
        Ok(pairs)
    }
}
