//! Profile vs run separation (architecture v2 stage 2 groundwork).
//!
//! Two kinds of state, two lifetimes:
//! - **Profile** — survives runs: player [`Settings`] (language,
//!   volumes, text speed…) and the cross-playthrough
//!   [`PersistentStore`] (achievements, `persistent.*` vars).
//!   One per player; shells keep it beside the slots.
//! - **Run** — one playthrough in one slot: the versioned VM
//!   snapshot from [`crate::save`] (`Vm::save_to_string`). Loading
//!   or deleting a run never touches the profile; starting a new
//!   run seeds from the profile and harvests back into it.
//!
//! Before stage 2 this separation existed only as convention
//! (settings.json + persistent.json + slot files, game layer
//! juggling strings). [`Profile`] makes it one type with one
//! versioned JSON form; the split files keep working because the
//! combined form embeds each part's own JSON verbatim, and
//! [`Profile::from_json`] also accepts a bare settings or
//! persistent payload (missing half takes defaults).

use crate::json::Json;
use crate::save::PersistentStore;
use crate::settings::Settings;

pub const PROFILE_VERSION: i64 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub settings: Settings,
    pub persistent: PersistentStore,
}

impl Profile {
    pub fn new() -> Self {
        Self::default()
    }

    /// `{"version":1,"settings":{…},"persistent":{…}}` — each half
    /// is its own existing format, embedded verbatim.
    pub fn to_json(&self) -> String {
        format!(
            "{{\"version\":{PROFILE_VERSION},\"settings\":{},\"persistent\":{}}}",
            self.settings.to_json(),
            self.persistent.to_json()
        )
    }

    /// Tolerant parse: combined profile form, or a bare settings /
    /// persistent payload from the split-file era (the other half
    /// defaults). Empty = first launch. A newer profile version
    /// is an error so the shell keeps defaults instead of
    /// clobbering a future format.
    pub fn from_json(text: &str) -> Result<Profile, String> {
        if text.trim().is_empty() {
            return Ok(Profile::default());
        }
        let root = Json::parse(text).map_err(|e| e.to_string())?;
        if root.get("settings").is_none() && root.get("persistent").is_none() {
            // Split-file payload: settings carry `language`,
            // persistent carries `achievements`.
            if root.get("achievements").is_some() {
                return Ok(Profile {
                    settings: Settings::default(),
                    persistent: PersistentStore::from_json(text)
                        .map_err(|e| e.to_string())?,
                });
            }
            return Ok(Profile {
                settings: Settings::from_json(text)?,
                persistent: PersistentStore::default(),
            });
        }
        if let Some(v) = root.get("version").and_then(|v| v.as_i64()) {
            if v > PROFILE_VERSION {
                return Err(format!("profile version {v} is newer than supported"));
            }
        }
        // Re-serialize each half from the source text spans is
        // overkill: both parsers are tolerant, so hand them the
        // whole document only if it were theirs — instead extract
        // via the JSON tree by re-emitting is not available, so
        // parse halves from substrings located by key. Simpler and
        // robust: settings/persistent parsers ignore unknown
        // fields, but their fields live one level down here.
        let settings = match extract_object(text, "settings") {
            Some(part) => Settings::from_json(&part)?,
            None => Settings::default(),
        };
        let persistent = match extract_object(text, "persistent") {
            Some(part) => {
                PersistentStore::from_json(&part).map_err(|e| e.to_string())?
            }
            None => PersistentStore::default(),
        };
        Ok(Profile { settings, persistent })
    }
}

/// Extract the raw `{…}` object stored under `key` in a JSON
/// document (brace matching, string/escape aware). Used to hand
/// each profile half its own verbatim payload.
fn extract_object(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_at = text.find(&needle)?;
    let rest = &text[key_at + needle.len()..];
    let open = rest.find('{')?;
    // Only whitespace and ':' may sit between key and object.
    if !rest[..open].chars().all(|c| c.is_whitespace() || c == ':') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(rest[open..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_round_trips_both_halves() {
        let mut profile = Profile::new();
        profile.settings.language = "ar".to_string();
        profile.settings.music_volume = 500;
        profile.persistent.unlock("start");
        let json = profile.to_json();
        let back = Profile::from_json(&json).unwrap();
        assert_eq!(back.settings.language, "ar");
        assert_eq!(back.settings.music_volume, 500);
        assert!(back.persistent.is_unlocked("start"));
    }

    #[test]
    fn split_file_payloads_still_parse() {
        let settings = Settings::default().to_json();
        let profile = Profile::from_json(&settings).unwrap();
        assert!(profile.persistent.is_empty());

        let mut store = PersistentStore::new();
        store.unlock("Cardwin");
        let profile = Profile::from_json(&store.to_json()).unwrap();
        assert!(profile.persistent.is_unlocked("Cardwin"));
        assert_eq!(profile.settings, Settings::default());
    }

    #[test]
    fn empty_and_newer_version() {
        assert_eq!(Profile::from_json("  ").unwrap(), Profile::default());
        assert!(Profile::from_json(
            "{\"version\":99,\"settings\":{},\"persistent\":{}}"
        )
        .is_err());
    }

    #[test]
    fn extract_object_is_string_aware() {
        let text = "{\"settings\":{\"language\":\"a}b\"},\"persistent\":{}}";
        assert_eq!(
            extract_object(text, "settings").unwrap(),
            "{\"language\":\"a}b\"}"
        );
        assert_eq!(extract_object(text, "persistent").unwrap(), "{}");
        assert!(extract_object(text, "missing").is_none());
    }
}
