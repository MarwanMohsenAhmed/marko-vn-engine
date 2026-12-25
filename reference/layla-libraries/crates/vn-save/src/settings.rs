//! Generic player settings (preferences + language), persisted
//! separately from save slots (design `docs/gui-save-localization.md`
//! §3.4: `settings.json`, shell-owned file, core-owned format).
//!
//! The core never touches the filesystem: the shell stores the
//! string from [`Settings::to_json`] and hands it back through
//! [`Settings::from_json`] on launch, before autoloading a slot.
//! Language therefore survives restarts, new games and slot loads
//! (a slot only records the language it was made in — loading it
//! does not switch, milestone 6c).
//!
//! Values mirror the source game's `options.rpy` / `settings.rpy`
//! defaults (text_cps 40, afm_time 15, music 0.8, sfx/weather 1.0,
//! tutorials/tooltips/updates/parallax/kinetic/lifelike on,
//! compact/multithreading off, cache surfaces on), with one
//! deliberate low-end deviation: `image_cache_mb` defaults to 64
//! (the README hard cap), not the original 512 MB that is the
//! suspected crash on Realme C51-class hardware. Volumes and font
//! scales are permille integers so the JSON stays integer-only
//! like the save format.

use crate::json::Json;
use vn_core::value::{Value, Variables};

pub const SETTINGS_VERSION: i64 = 1;

/// Variable prefix the settings mirror into VM variables under, so
/// data-driven screens can toggle/highlight them with plain
/// expressions. The mirror is refreshed from the authoritative
/// [`Settings`] after every load/restart; slot saves carry the
/// mirror but never override the live settings on load.
pub const VAR_PREFIX: &str = "settings.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// ISO language code (`ar` game default; validated against the
    /// enabled tables by the game layer, not here).
    pub language: String,
    // general
    pub tutorials: bool,
    pub tooltips: bool,
    pub system_cursor: bool,
    pub autosaves: bool,
    pub updates: bool,
    pub skip_unseen: bool,
    /// Ren'Py `preferences.after_choices`: stop skipping at menus.
    /// The settings screen labels it inverted ("Skip Until dialog
    /// menu"), exactly as the original does.
    pub skip_after_choices: bool,
    /// Characters per second, 0 = instant (Ren'Py text speed).
    pub text_cps: i64,
    /// Auto-forward delay in seconds.
    pub afm_time: i64,
    // display
    pub fullscreen: bool,
    pub tearing: bool,
    /// 0 = native refresh, else 30/60.
    pub framerate: i64,
    pub compact_interface: bool,
    pub parallax: bool,
    pub kinetic_text: bool,
    pub lifelike: bool,
    pub animations: bool,
    // audio (permille)
    pub music_volume: i64,
    pub sound_volume: i64,
    pub weather_volume: i64,
    pub mute_all: bool,
    pub mute_when_minimized: bool,
    // advanced
    pub power_saving: bool,
    pub multithreading: bool,
    pub cache_surfaces: bool,
    pub lower_resolution: bool,
    pub lower_text_resolution: bool,
    pub image_cache_mb: i64,
    /// `auto` | `gl2` | `angle2` (shell hint; restart to apply).
    pub renderer: String,
    // other
    /// `default` | `dejavusans` | `opendyslexic`. Must never
    /// override the Arabic font (design §1.2); shells apply it
    /// only to non-Arabic text.
    pub font: String,
    pub font_scale_permille: i64,
    pub line_spacing_permille: i64,
    pub text_to_speech: bool,
    // interface state the original keeps in `states.settings`
    pub quickbox_expanded: bool,
    pub interface_alpha_permille: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::with_language("ar")
    }
}

impl Settings {
    pub fn with_language(language: &str) -> Self {
        Settings {
            language: language.to_string(),
            tutorials: true,
            tooltips: true,
            system_cursor: false,
            autosaves: true,
            updates: true,
            skip_unseen: false,
            skip_after_choices: true,
            text_cps: 40,
            afm_time: 15,
            fullscreen: false,
            tearing: false,
            framerate: 0,
            compact_interface: false,
            parallax: true,
            kinetic_text: true,
            lifelike: true,
            animations: true,
            music_volume: 800,
            sound_volume: 1000,
            weather_volume: 1000,
            mute_all: false,
            mute_when_minimized: true,
            power_saving: false,
            multithreading: false,
            cache_surfaces: true,
            // Original defaults are `renpy.android` for both
            // drawable-resolution toggles; Android is the target.
            lower_resolution: true,
            lower_text_resolution: true,
            image_cache_mb: 64,
            renderer: "auto".into(),
            font: "default".into(),
            font_scale_permille: 1000,
            line_spacing_permille: 1000,
            text_to_speech: false,
            quickbox_expanded: true,
            interface_alpha_permille: 500,
        }
    }

    /// Clamp every numeric/enum field into its supported range.
    /// Applied on parse and on every screen-driven change, so a
    /// hand-edited settings file can never wedge the shell.
    pub fn clamped(mut self) -> Self {
        self.text_cps = self.text_cps.clamp(0, 200);
        self.afm_time = self.afm_time.clamp(0, 30);
        self.framerate = match self.framerate {
            30 => 30,
            60 => 60,
            _ => 0,
        };
        self.music_volume = self.music_volume.clamp(0, 1000);
        self.sound_volume = self.sound_volume.clamp(0, 1000);
        self.weather_volume = self.weather_volume.clamp(0, 1000);
        self.image_cache_mb = self.image_cache_mb.clamp(16, 256);
        if !matches!(self.renderer.as_str(), "auto" | "gl2" | "angle2") {
            self.renderer = "auto".into();
        }
        if !matches!(self.font.as_str(), "default" | "dejavusans" | "opendyslexic") {
            self.font = "default".into();
        }
        self.font_scale_permille = match self.font_scale_permille {
            800 => 800,
            1200 => 1200,
            _ => 1000,
        };
        self.line_spacing_permille = match self.line_spacing_permille {
            800 => 800,
            1200 => 1200,
            _ => 1000,
        };
        self.interface_alpha_permille = self.interface_alpha_permille.clamp(0, 1000);
        if self.language.is_empty() {
            self.language = "ar".into();
        }
        self
    }

    pub fn to_json(&self) -> String {
        let b = |v: bool| if v { "true" } else { "false" };
        format!(
            concat!(
                "{{\"version\":{},\"language\":\"{}\",",
                "\"tutorials\":{},\"tooltips\":{},\"system_cursor\":{},\"autosaves\":{},",
                "\"updates\":{},\"skip_unseen\":{},\"skip_after_choices\":{},",
                "\"text_cps\":{},\"afm_time\":{},",
                "\"fullscreen\":{},\"tearing\":{},\"framerate\":{},\"compact_interface\":{},",
                "\"parallax\":{},\"kinetic_text\":{},\"lifelike\":{},\"animations\":{},",
                "\"music_volume\":{},\"sound_volume\":{},\"weather_volume\":{},",
                "\"mute_all\":{},\"mute_when_minimized\":{},",
                "\"power_saving\":{},\"multithreading\":{},\"cache_surfaces\":{},",
                "\"lower_resolution\":{},\"lower_text_resolution\":{},",
                "\"image_cache_mb\":{},\"renderer\":\"{}\",",
                "\"font\":\"{}\",\"font_scale_permille\":{},\"line_spacing_permille\":{},",
                "\"text_to_speech\":{},\"quickbox_expanded\":{},\"interface_alpha_permille\":{}}}"
            ),
            SETTINGS_VERSION,
            escape(&self.language),
            b(self.tutorials), b(self.tooltips), b(self.system_cursor), b(self.autosaves),
            b(self.updates), b(self.skip_unseen), b(self.skip_after_choices),
            self.text_cps, self.afm_time,
            b(self.fullscreen), b(self.tearing), self.framerate, b(self.compact_interface),
            b(self.parallax), b(self.kinetic_text), b(self.lifelike), b(self.animations),
            self.music_volume, self.sound_volume, self.weather_volume,
            b(self.mute_all), b(self.mute_when_minimized),
            b(self.power_saving), b(self.multithreading), b(self.cache_surfaces),
            b(self.lower_resolution), b(self.lower_text_resolution),
            self.image_cache_mb, escape(&self.renderer),
            escape(&self.font), self.font_scale_permille, self.line_spacing_permille,
            b(self.text_to_speech), b(self.quickbox_expanded), self.interface_alpha_permille,
        )
    }

    /// Tolerant parse: missing fields take defaults, unknown fields
    /// are ignored, out-of-range values clamp. Only structurally
    /// invalid JSON (or a newer major version) is an error, and the
    /// shell then keeps defaults instead of crashing.
    pub fn from_json(text: &str) -> Result<Settings, String> {
        let root = Json::parse(text).map_err(|e| e.to_string())?;
        if let Some(v) = root.get("version").and_then(|v| v.as_i64()) {
            if v > SETTINGS_VERSION {
                return Err(format!("settings version {v} is newer than supported"));
            }
        }
        let mut s = Settings::default();
        let get_b = |key: &str, dst: &mut bool| {
            if let Some(v) = root.get(key).and_then(|v| v.as_bool()) {
                *dst = v;
            }
        };
        let get_i = |key: &str, dst: &mut i64| {
            if let Some(v) = root.get(key).and_then(|v| v.as_i64()) {
                *dst = v;
            }
        };
        let get_s = |key: &str, dst: &mut String| {
            if let Some(v) = root.get(key).and_then(|v| v.as_str()) {
                *dst = v.to_string();
            }
        };
        get_s("language", &mut s.language);
        get_b("tutorials", &mut s.tutorials);
        get_b("tooltips", &mut s.tooltips);
        get_b("system_cursor", &mut s.system_cursor);
        get_b("autosaves", &mut s.autosaves);
        get_b("updates", &mut s.updates);
        get_b("skip_unseen", &mut s.skip_unseen);
        get_b("skip_after_choices", &mut s.skip_after_choices);
        get_i("text_cps", &mut s.text_cps);
        get_i("afm_time", &mut s.afm_time);
        get_b("fullscreen", &mut s.fullscreen);
        get_b("tearing", &mut s.tearing);
        get_i("framerate", &mut s.framerate);
        get_b("compact_interface", &mut s.compact_interface);
        get_b("parallax", &mut s.parallax);
        get_b("kinetic_text", &mut s.kinetic_text);
        get_b("lifelike", &mut s.lifelike);
        get_b("animations", &mut s.animations);
        get_i("music_volume", &mut s.music_volume);
        get_i("sound_volume", &mut s.sound_volume);
        get_i("weather_volume", &mut s.weather_volume);
        get_b("mute_all", &mut s.mute_all);
        get_b("mute_when_minimized", &mut s.mute_when_minimized);
        get_b("power_saving", &mut s.power_saving);
        get_b("multithreading", &mut s.multithreading);
        get_b("cache_surfaces", &mut s.cache_surfaces);
        get_b("lower_resolution", &mut s.lower_resolution);
        get_b("lower_text_resolution", &mut s.lower_text_resolution);
        get_i("image_cache_mb", &mut s.image_cache_mb);
        get_s("renderer", &mut s.renderer);
        get_s("font", &mut s.font);
        get_i("font_scale_permille", &mut s.font_scale_permille);
        get_i("line_spacing_permille", &mut s.line_spacing_permille);
        get_b("text_to_speech", &mut s.text_to_speech);
        get_b("quickbox_expanded", &mut s.quickbox_expanded);
        get_i("interface_alpha_permille", &mut s.interface_alpha_permille);
        Ok(s.clamped())
    }

    /// Mirror into VM variables (`settings.*`) for screen
    /// conditions/highlights. Language mirrors to `__language`
    /// (the milestone-6c variable the game layer watches).
    pub fn sync_to_vars(&self, vars: &mut Variables) {
        let set_b = |vars: &mut Variables, name: &str, v: bool| {
            vars.set(format!("{VAR_PREFIX}{name}"), Value::Bool(v));
        };
        let set_i = |vars: &mut Variables, name: &str, v: i64| {
            vars.set(format!("{VAR_PREFIX}{name}"), Value::Int(v));
        };
        vars.set("__language", Value::Str(self.language.clone()));
        set_b(vars, "tutorials", self.tutorials);
        set_b(vars, "tooltips", self.tooltips);
        set_b(vars, "system_cursor", self.system_cursor);
        set_b(vars, "autosaves", self.autosaves);
        set_b(vars, "updates", self.updates);
        set_b(vars, "skip_unseen", self.skip_unseen);
        set_b(vars, "skip_after_choices", self.skip_after_choices);
        set_i(vars, "text_cps", self.text_cps);
        set_i(vars, "afm_time", self.afm_time);
        set_b(vars, "fullscreen", self.fullscreen);
        set_b(vars, "tearing", self.tearing);
        set_i(vars, "framerate", self.framerate);
        set_b(vars, "compact_interface", self.compact_interface);
        set_b(vars, "parallax", self.parallax);
        set_b(vars, "kinetic_text", self.kinetic_text);
        set_b(vars, "lifelike", self.lifelike);
        set_b(vars, "animations", self.animations);
        set_i(vars, "music_volume", self.music_volume);
        set_i(vars, "sound_volume", self.sound_volume);
        set_i(vars, "weather_volume", self.weather_volume);
        set_b(vars, "mute_all", self.mute_all);
        set_b(vars, "mute_when_minimized", self.mute_when_minimized);
        set_b(vars, "power_saving", self.power_saving);
        set_b(vars, "multithreading", self.multithreading);
        set_b(vars, "cache_surfaces", self.cache_surfaces);
        set_b(vars, "lower_resolution", self.lower_resolution);
        set_b(vars, "lower_text_resolution", self.lower_text_resolution);
        set_i(vars, "image_cache_mb", self.image_cache_mb);
        vars.set(format!("{VAR_PREFIX}renderer"), Value::Str(self.renderer.clone()));
        vars.set(format!("{VAR_PREFIX}font"), Value::Str(self.font.clone()));
        set_i(vars, "font_scale_permille", self.font_scale_permille);
        set_i(vars, "line_spacing_permille", self.line_spacing_permille);
        set_b(vars, "text_to_speech", self.text_to_speech);
        set_b(vars, "quickbox_expanded", self.quickbox_expanded);
        set_i(vars, "interface_alpha_permille", self.interface_alpha_permille);
    }

    /// Read back screen-driven changes from the variable mirror.
    /// Only fields present with the right type are taken; the
    /// result is clamped. Language is *not* read here — the game
    /// layer owns language switching (`__language` watch) and
    /// writes it into `language` itself.
    pub fn sync_from_vars(&mut self, vars: &Variables) {
        let get_b = |name: &str, dst: &mut bool| {
            if let Ok(v) = vars.get_bool(&format!("{VAR_PREFIX}{name}")) {
                *dst = v;
            }
        };
        let get_i = |name: &str, dst: &mut i64| {
            if let Ok(v) = vars.get_int(&format!("{VAR_PREFIX}{name}")) {
                *dst = v;
            }
        };
        get_b("tutorials", &mut self.tutorials);
        get_b("tooltips", &mut self.tooltips);
        get_b("system_cursor", &mut self.system_cursor);
        get_b("autosaves", &mut self.autosaves);
        get_b("updates", &mut self.updates);
        get_b("skip_unseen", &mut self.skip_unseen);
        get_b("skip_after_choices", &mut self.skip_after_choices);
        get_i("text_cps", &mut self.text_cps);
        get_i("afm_time", &mut self.afm_time);
        get_b("fullscreen", &mut self.fullscreen);
        get_b("tearing", &mut self.tearing);
        get_i("framerate", &mut self.framerate);
        get_b("compact_interface", &mut self.compact_interface);
        get_b("parallax", &mut self.parallax);
        get_b("kinetic_text", &mut self.kinetic_text);
        get_b("lifelike", &mut self.lifelike);
        get_b("animations", &mut self.animations);
        get_i("music_volume", &mut self.music_volume);
        get_i("sound_volume", &mut self.sound_volume);
        get_i("weather_volume", &mut self.weather_volume);
        get_b("mute_all", &mut self.mute_all);
        get_b("mute_when_minimized", &mut self.mute_when_minimized);
        get_b("power_saving", &mut self.power_saving);
        get_b("multithreading", &mut self.multithreading);
        get_b("cache_surfaces", &mut self.cache_surfaces);
        get_b("lower_resolution", &mut self.lower_resolution);
        get_b("lower_text_resolution", &mut self.lower_text_resolution);
        get_i("image_cache_mb", &mut self.image_cache_mb);
        if let Ok(v) = vars.get_str(&format!("{VAR_PREFIX}renderer")) {
            self.renderer = v.to_string();
        }
        if let Ok(v) = vars.get_str(&format!("{VAR_PREFIX}font")) {
            self.font = v.to_string();
        }
        get_i("font_scale_permille", &mut self.font_scale_permille);
        get_i("line_spacing_permille", &mut self.line_spacing_permille);
        get_b("text_to_speech", &mut self.text_to_speech);
        get_b("quickbox_expanded", &mut self.quickbox_expanded);
        get_i("interface_alpha_permille", &mut self.interface_alpha_permille);
        *self = self.clone().clamped();
    }

    /// Initial variable seeds for a fresh VM (same mirror).
    pub fn initial_vars(&self) -> Vec<(String, Value)> {
        let mut vars = Variables::new();
        self.sync_to_vars(&mut vars);
        vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_original_options() {
        let s = Settings::default();
        assert_eq!(s.language, "ar");
        assert_eq!(s.text_cps, 40);
        assert_eq!(s.afm_time, 15);
        assert_eq!(s.music_volume, 800);
        assert_eq!(s.sound_volume, 1000);
        assert_eq!(s.weather_volume, 1000);
        assert!(s.tutorials && s.tooltips && s.updates && s.parallax);
        assert!(s.kinetic_text && s.lifelike && s.cache_surfaces);
        assert!(!s.compact_interface && !s.multithreading && !s.skip_unseen);
        // Low-end deviation from the original 512 MB.
        assert_eq!(s.image_cache_mb, 64);
    }

    #[test]
    fn json_round_trip_and_tolerant_parse() {
        let mut s = Settings::with_language("zh");
        s.music_volume = 250;
        s.tutorials = false;
        s.framerate = 60;
        s.font = "opendyslexic".into();
        s.font_scale_permille = 1200;
        let json = s.to_json();
        assert!(json.contains("\"language\":\"zh\""), "{json}");
        assert_eq!(Settings::from_json(&json).unwrap(), s);

        // Missing/unknown/out-of-range fields: defaults + clamps.
        let parsed = Settings::from_json(
            "{\"language\":\"fr\",\"music_volume\":9999,\"text_cps\":-5,\
              \"framerate\":144,\"font\":\"comic\",\"future_field\":true}",
        )
        .unwrap();
        assert_eq!(parsed.language, "fr");
        assert_eq!(parsed.music_volume, 1000);
        assert_eq!(parsed.text_cps, 0);
        assert_eq!(parsed.framerate, 0);
        assert_eq!(parsed.font, "default");
        assert_eq!(parsed.afm_time, 15);

        assert!(Settings::from_json("not json").is_err());
        assert!(Settings::from_json("{\"version\":99}").is_err());
        // Empty object = all defaults (first launch).
        assert_eq!(Settings::from_json("{}").unwrap(), Settings::default());
    }

    #[test]
    fn vars_mirror_round_trip() {
        let mut s = Settings::with_language("ru");
        s.mute_all = true;
        s.image_cache_mb = 128;
        let mut vars = Variables::new();
        s.sync_to_vars(&mut vars);
        assert_eq!(vars.get_str("__language").unwrap(), "ru");
        assert!(vars.get_bool("settings.mute_all").unwrap());

        // Screen toggles write vars; sync_from_vars reads them back
        // (language deliberately untouched by the mirror).
        vars.set("settings.mute_all", Value::Bool(false));
        vars.set("settings.music_volume", Value::Int(12345));
        vars.set("__language", Value::Str("en".into()));
        s.sync_from_vars(&mut vars);
        assert!(!s.mute_all);
        assert_eq!(s.music_volume, 1000); // clamped
        assert_eq!(s.language, "ru");
        assert_eq!(s.image_cache_mb, 128);
    }
}
