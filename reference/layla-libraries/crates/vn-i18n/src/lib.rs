//! vn-i18n — localization sub-engine (architecture v2 stage 4,
//! `docs/engine-architecture-v2.md`): language tables +
//! language-select data (milestone 6c), keyed synthetic UI
//! strings (9c), translation arena (`table`), and Arabic/RTL
//! integration with `vn_ui::text` (direction + cluster-safe
//! typewriter; shells shape logical-order text).
//!
//! Embedded language data still lives in the game pack
//! (`engine/data/lang/`, included by relative path) until a
//! data-pack injection stage; the API surface is unchanged
//! from the engine module it was extracted from.
//!
//! Tables are `generic-vn-localization-jsonl/1` files produced by
//! `tools/extract_localization.py` from the Ren'Py `tl/` trees: a
//! header line, then one entry per line (dialogue / string / style /
//! python), every source block preserved exactly once — untranslated,
//! empty and duplicate entries included (the no-stripping rule,
//! `docs/gui-save-localization.md` §4.1). This module parses a table
//! into the loader's arena form ([`Translations`], milestone 5d):
//!
//! - plain entries keyed by the English source, majority-vote when
//!   the same source is translated several ways (mirroring how the
//!   Arabic TSV plain entries were built);
//! - speaker variants keyed `who\u{1f}english`, emitted only when the
//!   speaker's majority differs from the plain entry;
//! - an id index (`dlg:<renpy id>` / `str:<file>:<line>` -> text)
//!   for id-addressed UI text; duplicate ids keep the last entry,
//!   the JSONL itself keeps them all.
//!
//! The arena is the *effective* view: plain entries whose text is
//! still the English source (or empty, or a malformed say line the
//! extractor flagged `parse_error`) are not emitted, so the loader
//! falls back to the source text and its translated count stays
//! honest. Nothing is removed from the JSONL data itself.
//!
//! Language-select data is `engine/data/lang/languages.json`: all 36
//! upstream entries in source order (no stripping), `enabled` only
//! where a table ships (en/ar/zh/fr/ru). Arabic is 🏳️ العربية —
//! the white flag, never 🇸🇦; the extractor asserts it and a test
//! here guards the embedded copy. [`language_select_screen`] turns
//! the enabled entries into the generic data-driven screen shells
//! already render; picking a widget sets the `__language` variable,
//! which the game layer watches to reload in the new language.

mod json;
pub mod table;

use json::Json;
use std::collections::HashMap;
use vn_core::command::Effect;
use vn_core::expr::Expr;
use vn_core::value::Variables;
use vn_ui::screen::{Rect, Screen, ScreenAction, Widget};
use vn_ui::theme::Direction;

pub use table::{parse_translation_tsv, Translations};
pub use vn_ui::text::{clusters, detect_direction, is_arabic_char, Typewriter};

/// One entry of `languages.json` (presentation + select data).
#[derive(Clone, Debug, PartialEq)]
pub struct Language {
    /// ISO code (`en`, `ar`, `zh`, `fr`, `ru`, …); `None` for the
    /// piglatin dev entry, which has no ISO code.
    pub code: Option<String>,
    /// Ren'Py language name (`english`, `arabic`, `chinese`, …) —
    /// the `tl/<name>` directory and `Language(<name>)` argument.
    pub renpy_name: String,
    pub flag: String,
    pub native_name: String,
    /// Native name with its original `{font=...}` markup, verbatim.
    pub name_markup: String,
    pub rtl: bool,
    /// A table ships for this language; only enabled entries are
    /// rendered in the select screen.
    pub enabled: bool,
    /// Table path relative to `engine/data/` (`lang/zh.jsonl`,
    /// `arabic.tsv`); `None` for English (the source strings) and
    /// for languages without a table.
    pub table: Option<String>,
    pub font_regular: Option<String>,
    pub font_bold: Option<String>,
    pub font_size_scale: f64,
    pub line_spacing: f64,
    pub allowed_characters: Option<String>,
    /// `translate <lang> style <name>` blocks in the tl init file,
    /// as data (the shell/game layer maps them to style patches).
    pub style_blocks: Vec<String>,
}

impl Language {
    /// Flag-row label, e.g. `🏳️ العربية`.
    pub fn label(&self) -> String {
        format!("{} {}", self.flag, self.native_name)
    }
    /// Base direction for UI layout (vn-ui theme direction).
    pub fn direction(&self) -> Direction {
        if self.rtl { Direction::Rtl } else { Direction::Ltr }
    }
}

/// Direction for a language code/name; unknown = LTR. Per-string
/// direction still wins for mixed content via
/// [`detect_direction`] (re-exported from `vn_ui::text`).
pub fn language_direction(code_or_name: &str) -> Direction {
    language(code_or_name).map(|l| l.direction()).unwrap_or(Direction::Ltr)
}

/// Effective direction of `text` in `lang`: first strong
/// character decides, falling back to the language direction.
pub fn text_direction(lang: &str, text: &str) -> Direction {
    detect_direction(text).unwrap_or_else(|| language_direction(lang))
}

const LANGUAGES_JSON: &str = include_str!("../../../engine/data/lang/languages.json");

/// All 36 language entries, source order, parsed once.
pub fn languages() -> &'static [Language] {
    use std::sync::OnceLock;
    static LANGS: OnceLock<Vec<Language>> = OnceLock::new();
    LANGS.get_or_init(|| {
        parse_languages(LANGUAGES_JSON).expect("embedded languages.json")
    })
}

/// Look up by ISO code (`"ar"`) or Ren'Py name (`"arabic"`).
pub fn language(code_or_name: &str) -> Option<&'static Language> {
    languages().iter().find(|l| {
        l.code.as_deref() == Some(code_or_name) || l.renpy_name == code_or_name
    })
}

/// Enabled languages in select-screen order: English first (the
/// original flag row), then Arabic, Chinese, French, Russian.
pub fn enabled_languages() -> Vec<&'static Language> {
    const ORDER: [&str; 5] = ["en", "ar", "zh", "fr", "ru"];
    ORDER
        .iter()
        .filter_map(|code| language(code))
        .filter(|l| l.enabled)
        .collect()
}

pub fn parse_languages(json: &str) -> Result<Vec<Language>, String> {
    let root = Json::parse(json).map_err(|e| e.to_string())?;
    let arr = root
        .get("languages")
        .map(|v| v.as_arr())
        .ok_or("languages.json: no languages array")?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = |key: &str| item.get(key).and_then(|v| v.as_str()).map(str::to_string);
        let f = |key: &str| {
            item.get(key)
                .and_then(|v| match v {
                    Json::Num(n) => n.parse::<f64>().ok(),
                    _ => None,
                })
                .unwrap_or(1.0)
        };
        out.push(Language {
            code: s("code"),
            renpy_name: s("renpy_name").unwrap_or_default(),
            flag: s("flag").unwrap_or_default(),
            native_name: s("native_name").unwrap_or_default(),
            name_markup: s("name_markup").unwrap_or_default(),
            rtl: item.get("rtl").and_then(|v| v.as_bool()).unwrap_or(false),
            enabled: item.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
            table: s("table"),
            font_regular: s("font_regular"),
            font_bold: s("font_bold"),
            font_size_scale: f("font_size_scale"),
            line_spacing: f("line_spacing"),
            allowed_characters: s("allowed_characters"),
            style_blocks: item
                .get("style_blocks")
                .map(|v| {
                    v.as_arr()
                        .iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    Ok(out)
}

/// The language-select screen as generic screen data: one widget per
/// enabled language (flag + native name, tooltip = native name, the
/// current language highlighted via the `__language` variable).
/// Picking a widget sets `__language` and closes; the game layer
/// reloads preserving state. Disabled entries stay in the data file
/// but are not rendered.
pub fn language_select_screen() -> Screen {
    language_select_screen_in("ar")
}

/// [`language_select_screen`] with the title in `lang`
/// (milestone 9c; the flag rows are native names in every
/// language by design).
pub fn language_select_screen_in(lang: &str) -> Screen {
    let widgets = enabled_languages()
        .into_iter()
        .enumerate()
        .map(|(i, lang)| {
            let code = lang.code.clone().unwrap_or_default();
            Widget::new(
                format!("lang_{code}"),
                lang.label(),
                Rect::new(20 + i as i32 * 192, 632, 184, 56),
                ScreenAction::Close,
            )
            .tooltip(lang.native_name.clone())
            .effect(Effect::set("__language", Expr::str_(code.clone())))
            .highlight_if(Expr::var("__language").eq(Expr::str_(code)))
        })
        .collect();
    Screen::new("language_select", ui(lang, "common.language"), widgets)
}

// ------------------------------------------------- synthetic UI strings
//
// Milestone 9c: the synthetic screens (menu/settings/history/help,
// journal/calendar/achievements, shops/inventory/wardrobe,
// minigames, map/rooms, frame decorations, loader stub) were
// Arabic-only in every language (milestone 6c limit). They now
// resolve through this keyed table:
//
// - `en` is complete: the original Ren'Py UI vocabulary where it
//   exists (achievements_db, journal_data, catalogue item/outfit
//   names, card/mirror titles), otherwise a translation of the
//   Arabic synthetic string.
// - `ar` is complete and byte-identical to the previous hardcoded
//   Arabic (existing tests assert it).
// - `zh`/`fr`/`ru` are harvested by English source from the
//   shipped tl tables (`engine/data/lang/{zh,fr,ru}.jsonl`,
//   string entries preferred, majority vote) plus hand fills for
//   short vocabulary the tl tables lack (weekdays, shop
//   categories, tutorial titles, card/mirror names). An empty
//   cell is an explicit English fallback — counted by
//   [`ui_stats`], never a missing key: every key resolves to
//   non-empty text in every enabled language. The big fallback
//   blocks are honest source gaps: zh achievement names/descs
//   are untranslated in the tl tree, fr outfit names/descs are
//   mostly untranslated, and tutorial bodies are Arabic
//   summaries with no tl source.
// - `{0}`/`{1}`… placeholders are positional ([`ui_fmt`]); the
//   placeholder set is identical across languages (test-guarded).
//
// Screen builders take the language explicitly
// (`screens_and_labels_in(lang)`; the no-arg forms keep Arabic
// for existing callers/tests) because screens are baked into the
// program at load — a language switch rebuilds the program
// (milestone 6c), so the new screens come up in the new
// language. Live decoration and host-effect messages instead
// read `__language` from vars ([`ui_lang`]), so they follow the
// switch even on a screen built before it.

/// One synthetic-UI string in the five enabled languages.
/// Empty `zh`/`fr`/`ru` = English fallback (see module section).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiString {
    pub key: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub zh: &'static str,
    pub fr: &'static str,
    pub ru: &'static str,
}

/// Normalize a language code/name to an enabled UI code.
/// Unknown/empty defaults to Arabic (the historical default).
pub fn ui_code(lang: &str) -> &'static str {
    match lang {
        "en" | "english" => "en",
        "zh" | "chinese" => "zh",
        "fr" | "french" => "fr",
        "ru" | "russian" => "ru",
        _ => "ar",
    }
}

/// Current UI language from VM vars (`__language`, set by the
/// game layer / language-select screen; Arabic when unset).
pub fn ui_lang(vars: &Variables) -> &'static str {
    ui_code(vars.get_str("__language").unwrap_or("ar"))
}

impl UiString {
    /// Text in `lang`, English fallback for empty zh/fr/ru cells.
    pub fn text(&self, lang: &str) -> &'static str {
        let cell = match ui_code(lang) {
            "en" => self.en,
            "zh" => self.zh,
            "fr" => self.fr,
            "ru" => self.ru,
            _ => self.ar,
        };
        if cell.is_empty() {
            self.en
        } else {
            cell
        }
    }
    /// True when `lang` has a real translation (not fallback).
    pub fn translated(&self, lang: &str) -> bool {
        match ui_code(lang) {
            "en" => !self.en.is_empty(),
            "zh" => !self.zh.is_empty(),
            "fr" => !self.fr.is_empty(),
            "ru" => !self.ru.is_empty(),
            _ => !self.ar.is_empty(),
        }
    }
}

/// Look up one UI string by key; `None` for an unknown key.
pub fn ui_opt(lang: &str, key: &str) -> Option<&'static str> {
    UI_STRINGS
        .iter()
        .find(|s| s.key == key)
        .map(|s| s.text(lang))
}

/// Look up one UI string by key. An unknown key returns the key
/// itself (visible in the UI, caught by the no-missing-keys test
/// over the table and by screen tests) instead of panicking in
/// front of the player.
pub fn ui(lang: &str, key: &str) -> &'static str {
    match ui_opt(lang, key) {
        Some(text) => text,
        None => {
            // Leak-free fallback: keys are &'static at call sites,
            // but the signature cannot prove it; return a marker
            // and rely on tests to keep keys valid.
            "�"
        }
    }
}

/// [`ui`] with `{0}`/`{1}`… positional substitution.
pub fn ui_fmt(lang: &str, key: &str, args: &[&str]) -> String {
    let mut out = ui(lang, key).to_string();
    for (i, arg) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), arg);
    }
    out
}

/// Per-language coverage: `(code, translated, english_fallback)`
/// in select order. en/ar are complete by construction.
pub fn ui_stats() -> Vec<(&'static str, usize, usize)> {
    ["en", "ar", "zh", "fr", "ru"]
        .into_iter()
        .map(|code| {
            let translated = UI_STRINGS.iter().filter(|s| s.translated(code)).count();
            (code, translated, UI_STRINGS.len() - translated)
        })
        .collect()
}

/// True when `text` is a status line left over from another
/// language (stored in vars before a switch): Arabic-script text
/// outside Arabic, or non-Arabic text in Arabic. Decoration
/// suppresses stale lines instead of mixing languages in a title.
pub fn ui_stale(lang: &str, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let has_arabic = text.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
    if ui_code(lang) == "ar" {
        !has_arabic && text.chars().any(|c| c.is_alphabetic())
    } else {
        has_arabic
    }
}

/// The synthetic-UI string table (milestone 9c). Generated from
/// the catalogue/Rust def tables/original `.rpy` + tl harvest,
/// then hand-maintained; counts are test-guarded.
pub static UI_STRINGS: &[UiString] = &[
    UiString { key: "common.close", en: "Close", ar: "إغلاق", zh: "关闭", fr: "Fermer", ru: "Закрыть" },
    UiString { key: "common.back", en: "Back", ar: "عودة", zh: "返回", fr: "Retour", ru: "Назад" },
    UiString { key: "common.return", en: "Return", ar: "رجوع", zh: "返回", fr: "Retour", ru: "Вернуться" },
    UiString { key: "common.cancel", en: "Cancel", ar: "إلغاء", zh: "取消", fr: "Annuler", ru: "Отмена" },
    UiString { key: "common.next", en: "Next", ar: "التالي", zh: "下一个", fr: "Suivant", ru: "Далее" },
    UiString { key: "common.prev", en: "Previous", ar: "السابق", zh: "上一个", fr: "Précédent", ru: "Предыдущий" },
    UiString { key: "common.all", en: "All", ar: "الكل", zh: "全部", fr: "Tout", ru: "Все" },
    UiString { key: "common.language", en: "Language", ar: "اللغة", zh: "语言", fr: "Langue", ru: "Язык" },
    UiString { key: "common.daytime", en: "Day", ar: "نهار", zh: "白天", fr: "Jour", ru: "День" },
    UiString { key: "common.night", en: "Night", ar: "ليل", zh: "夜晚", fr: "Nuit", ru: "Ночь" },
    UiString { key: "common.gold", en: "Gold", ar: "ذهب", zh: "金币", fr: "Or", ru: "Золото" },
    UiString { key: "common.tokens", en: "Tokens", ar: "توكن", zh: "代币", fr: "Jetons", ru: "Токены" },
    UiString { key: "common.unknown", en: "Unknown", ar: "غير معروف", zh: "未知", fr: "Inconnu", ru: "Неизвестно" },
    UiString { key: "common.percent", en: "{0}%", ar: "{0}٪", zh: "{0}%", fr: "{0} %", ru: "{0}%" },
    UiString { key: "common.page_of", en: "Page {0} of {1}", ar: "صفحة {0} من {1}", zh: "第 {0} 页，共 {1} 页", fr: "Page {0} sur {1}", ru: "Страница {0} из {1}" },
    UiString { key: "char.hermione", en: "Hermione", ar: "هيرميون", zh: "赫敏", fr: "Hermione", ru: "Гермиона" },
    UiString { key: "char.cho", en: "Cho", ar: "تشو", zh: "秋", fr: "Cho", ru: "Чжоу" },
    UiString { key: "char.luna", en: "Luna", ar: "لونا", zh: "卢娜", fr: "Luna", ru: "Луна" },
    UiString { key: "char.tonks", en: "Tonks", ar: "تونكس", zh: "唐克斯", fr: "Tonks", ru: "Тонкс" },
    UiString { key: "char.astoria", en: "Astoria", ar: "أستوريا", zh: "阿斯托利亚", fr: "Astoria", ru: "Астория" },
    UiString { key: "char.susan", en: "Susan", ar: "سوزان", zh: "苏珊", fr: "Susan", ru: "Сьюзен" },
    UiString { key: "char.snape", en: "Snape", ar: "سناب", zh: "斯内普", fr: "Rogue", ru: "Снейп" },
    UiString { key: "char.hooch", en: "Hooch", ar: "هوتش", zh: "霍琦", fr: "Bibine", ru: "Трюк" },
    UiString { key: "char.twins", en: "The Twins", ar: "التوأم", zh: "双胞胎", fr: "Les jumeaux", ru: "Близнецы" },
    UiString { key: "char.genie", en: "Genie", ar: "الجني", zh: "精灵", fr: "Génie", ru: "Джинн" },
    UiString { key: "house.gryffindor", en: "Gryffindor", ar: "جريفندور", zh: "格兰芬多", fr: "Gryffondor", ru: "Гриффиндор" },
    UiString { key: "house.ravenclaw", en: "Ravenclaw", ar: "رافنكلو", zh: "拉文克劳", fr: "Serdaigle", ru: "Когтевран" },
    UiString { key: "house.hufflepuff", en: "Hufflepuff", ar: "هافلباف", zh: "赫奇帕奇", fr: "Poufsouffle", ru: "Пуффендуй" },
    UiString { key: "house.slytherin", en: "Slytherin", ar: "سليذرين", zh: "斯莱特林", fr: "Serpentard", ru: "Слизерин" },
    UiString { key: "gui.main_menu", en: "Main Menu", ar: "القائمة الرئيسية", zh: "主菜单", fr: "Menu principal", ru: "Главное меню" },
    UiString { key: "gui.options", en: "Options", ar: "الخيارات", zh: "选项", fr: "Options", ru: "Настройки" },
    UiString { key: "gui.new_game", en: "New Game", ar: "لعبة جديدة", zh: "新游戏", fr: "Nouvelle partie", ru: "Новая игра" },
    UiString { key: "gui.continue", en: "Continue", ar: "متابعة", zh: "继续", fr: "Continuer", ru: "Продолжить" },
    UiString { key: "gui.continue_tip", en: "Continue from the autosave", ar: "متابعة من الحفظ التلقائي", zh: "从自动存档继续", fr: "Continuer depuis la sauvegarde automatique", ru: "Продолжить с автосохранения" },
    UiString { key: "gui.history", en: "History", ar: "السجل", zh: "历史记录", fr: "Historique", ru: "История" },
    UiString { key: "gui.help", en: "Help", ar: "مساعدة", zh: "帮助", fr: "Aide", ru: "Помощь" },
    UiString { key: "gui.settings", en: "Settings", ar: "الإعدادات", zh: "设置", fr: "Paramètres", ru: "Настройки" },
    UiString { key: "gui.quit", en: "Quit", ar: "خروج", zh: "退出", fr: "Quitter", ru: "Выход" },
    UiString { key: "gui.version_row", en: "Witch Trainer Silver — ver {0}", ar: "Witch Trainer Silver — ver {0}", zh: "Witch Trainer Silver — ver {0}", fr: "Witch Trainer Silver — ver {0}", ru: "Witch Trainer Silver — ver {0}" },
    UiString { key: "gui.social", en: "Website · Discord · Patreon · Subscribestar", ar: "الموقع · Discord · Patreon · Subscribestar", zh: "网站 · Discord · Patreon · Subscribestar", fr: "Site web · Discord · Patreon · Subscribestar", ru: "Сайт · Discord · Patreon · Subscribestar" },
    UiString { key: "gui.social_tip", en: "External links are unavailable here", ar: "الروابط الخارجية مش متاحة هنا", zh: "此处无法打开外部链接", fr: "Liens externes indisponibles ici", ru: "Внешние ссылки здесь недоступны" },
    UiString { key: "gui.menu", en: "Menu", ar: "القائمة", zh: "菜单", fr: "Menu", ru: "Меню" },
    UiString { key: "gui.save", en: "Save", ar: "حفظ", zh: "保存", fr: "Sauvegarder", ru: "Сохранить" },
    UiString { key: "gui.load", en: "Load", ar: "تحميل", zh: "读取", fr: "Charger", ru: "Загрузить" },
    UiString { key: "gui.credits", en: "Credits", ar: "شارة النهاية", zh: "制作人员", fr: "Crédits", ru: "Титры" },
    UiString { key: "gui.mods", en: "Mods", ar: "التعديلات (Mods)", zh: "模组 (Mods)", fr: "Mods", ru: "Моды" },
    UiString { key: "gui.mods_tip", en: "No mods installed", ar: "مفيش تعديلات مثبّتة", zh: "未安装模组", fr: "Aucun mod installé", ru: "Моды не установлены" },
    UiString { key: "gui.main_menu_title", en: "Main Menu — Witch Trainer Silver ver {0} · Language {1}", ar: "القائمة الرئيسية — Witch Trainer Silver ver {0} · اللغة {1}", zh: "主菜单 — Witch Trainer Silver ver {0} · 语言 {1}", fr: "Menu principal — Witch Trainer Silver ver {0} · Langue {1}", ru: "Главное меню — Witch Trainer Silver ver {0} · Язык {1}" },
    UiString { key: "gui.action_continue", en: "Continue from the autosave", ar: "متابعة من الحفظ التلقائي", zh: "从自动存档继续", fr: "Continuer depuis la sauvegarde automatique", ru: "Продолжить с автосохранения" },
    UiString { key: "gui.action_load", en: "Load Game", ar: "تحميل لعبة", zh: "读取游戏", fr: "Charger une partie", ru: "Загрузить игру" },
    UiString { key: "gui.action_save", en: "Save Game", ar: "حفظ اللعبة", zh: "保存游戏", fr: "Sauvegarder", ru: "Сохранить игру" },
    UiString { key: "gui.action_credits", en: "Credits", ar: "شارة النهاية", zh: "制作人员名单", fr: "Crédits", ru: "Титры" },
    UiString { key: "gui.action_delete_persistent", en: "Delete Persistent Data", ar: "حذف البيانات المحفوظة", zh: "删除持久数据", fr: "Supprimer les données persistantes", ru: "Удалить постоянные данные" },
    UiString { key: "gui.action_delete_saves", en: "Delete Save Files", ar: "حذف ملفات الحفظ", zh: "删除存档文件", fr: "Supprimer les sauvegardes", ru: "Удалить файлы сохранения" },
    UiString { key: "gui.action_generic", en: "Action", ar: "إجراء", zh: "操作", fr: "Action", ru: "Действие" },
    UiString { key: "gui.confirm_delete", en: "Warning — tap again to confirm, this cannot be undone", ar: "تنبيه — اضغط مرة أخرى للتأكيد، لا يمكن التراجع", zh: "警告 — 再次点击确认，此操作无法撤销", fr: "Attention — appuyez à nouveau pour confirmer, irréversible", ru: "Внимание — нажмите ещё раз для подтверждения, отменить нельзя" },
    UiString { key: "gui.general", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "gui.display", en: "Display", ar: "العرض", zh: "显示", fr: "Affichage", ru: "Экран" },
    UiString { key: "gui.audio", en: "Audio", ar: "الصوت", zh: "音频", fr: "Audio", ru: "Звук" },
    UiString { key: "gui.advanced", en: "Advanced", ar: "متقدم", zh: "高级", fr: "Avancé", ru: "Расширенные" },
    UiString { key: "gui.other", en: "Other", ar: "أخرى", zh: "其他", fr: "Autre", ru: "Прочее" },
    UiString { key: "gui.settings_title", en: "Settings — {0}", ar: "الإعدادات — {0}", zh: "设置 — {0}", fr: "Paramètres — {0}", ru: "Настройки — {0}" },
    UiString { key: "gui.on_word", en: "On", ar: "مفعلة", zh: "开", fr: "Activé", ru: "Вкл" },
    UiString { key: "gui.off_word", en: "Off", ar: "مطفأة", zh: "关", fr: "Désactivé", ru: "Выкл" },
    UiString { key: "gui.setting_msg", en: "Settings — {0}: {1}", ar: "الإعدادات — {0}: {1}", zh: "设置 — {0}：{1}", fr: "Paramètres — {0} : {1}", ru: "Настройки — {0}: {1}" },
    UiString { key: "gui.unknown_setting", en: "Unknown setting: {0}", ar: "إعداد غير معروف: {0}", zh: "未知设置：{0}", fr: "Option inconnue : {0}", ru: "Неизвестная настройка: {0}" },
    UiString { key: "gui.invalid_step", en: "Invalid step", ar: "خطوة غير صالحة", zh: "无效步长", fr: "Pas invalide", ru: "Недопустимый шаг" },
    UiString { key: "gui.invalid_value", en: "Invalid value", ar: "قيمة غير صالحة", zh: "无效值", fr: "Valeur invalide", ru: "Недопустимое значение" },
    UiString { key: "gui.framerate_msg", en: "Settings — Frame rate: {0}", ar: "الإعدادات — معدل الإطارات: {0}", zh: "设置 — 帧率：{0}", fr: "Paramètres — Fréquence d'images : {0}", ru: "Настройки — Частота кадров: {0}" },
    UiString { key: "gui.auto", en: "Automatic", ar: "تلقائي", zh: "自动", fr: "Automatique", ru: "Автоматически" },
    UiString { key: "gui.fps", en: "{0} fps", ar: "{0} إطار/ثانية", zh: "{0} 帧/秒", fr: "{0} ips", ru: "{0} кадр/с" },
    UiString { key: "gui.fps_label", en: "{0} frames per second", ar: "{0} إطار/ثانية", zh: "{0} 帧/秒", fr: "{0} images par seconde", ru: "{0} кадров в секунду" },
    UiString { key: "gui.display_refresh", en: "Display refresh rate", ar: "معدل الشاشة", zh: "显示器刷新率", fr: "Fréquence de rafraîchissement de l'écran", ru: "Частота обновления экрана" },
    UiString { key: "gui.size_msg", en: "Settings — Size: {0}", ar: "الإعدادات — الحجم: {0}", zh: "设置 — 大小：{0}", fr: "Paramètres — Taille : {0}", ru: "Настройки — Размер: {0}" },
    UiString { key: "gui.restart_required", en: "Settings — {0} (restart required to fully apply)", ar: "الإعدادات — {0} (يتطلب إعادة تشغيل للتطبيق الكامل)", zh: "设置 — {0}（需重启才能完全生效）", fr: "Paramètres — {0} (redémarrage requis pour appliquer complètement)", ru: "Настройки — {0} (нужен перезапуск для полного применения)" },
    UiString { key: "gui.windowed", en: "Windowed", ar: "نافذة", zh: "窗口", fr: "Fenêtré", ru: "Оконный режим" },
    UiString { key: "gui.reset_window", en: "Reset Window Size", ar: "إعادة ضبط حجم النافذة", zh: "重置窗口大小", fr: "Réinitialiser la taille de la fenêtre", ru: "Сбросить размер окна" },
    UiString { key: "gui.reset_window_tip", en: "Controlled by the platform shell", ar: "يتحكم فيه غلاف المنصة", zh: "由平台外壳控制", fr: "Contrôlé par l'enveloppe de la plateforme", ru: "Управляется оболочкой платформы" },
    UiString { key: "gui.delete_persistent", en: "Delete Persistent Data (!)", ar: "حذف البيانات المحفوظة (!)", zh: "删除持久数据 (!)", fr: "Supprimer les données persistantes (!)", ru: "Удалить постоянные данные (!)" },
    UiString { key: "gui.delete_persistent_tip", en: "Resets achievements, read text and preferences — language is kept", ar: "إعادة ضبط الإنجازات والنص المقروء والتفضيلات — اللغة تبقى", zh: "重置成就、已读文本和偏好 — 语言保留", fr: "Réinitialise succès, texte lu et préférences — la langue est conservée", ru: "Сбрасывает достижения, прочитанный текст и настройки — язык сохраняется" },
    UiString { key: "gui.delete_saves", en: "Delete Save Files (!)", ar: "حذف ملفات الحفظ (!)", zh: "删除存档文件 (!)", fr: "Supprimer les sauvegardes (!)", ru: "Удалить файлы сохранения (!)" },
    UiString { key: "gui.delete_saves_tip", en: "Deletes autosave, quicksave and manual saves", ar: "حذف الحفظ التلقائي والسريع واليدوي", zh: "删除自动、快速和手动存档", fr: "Supprime les sauvegardes automatique, rapide et manuelles", ru: "Удаляет автосохранение, быстрое и ручные сохранения" },
    UiString { key: "gui.renderer_auto", en: "Renderer: Automatic", ar: "المُعالج: تلقائي", zh: "渲染器：自动", fr: "Moteur de rendu : Automatique", ru: "Рендерер: Автоматически" },
    UiString { key: "gui.rebuild_shader", en: "Rebuild Shader Cache", ar: "إعادة بناء ذاكرة الـ Shader", zh: "重建着色器缓存", fr: "Reconstruire le cache des shaders", ru: "Перестроить кэш шейдеров" },
    UiString { key: "gui.rebuild_shader_tip", en: "There is no shader cache in the Rust engine", ar: "لا توجد ذاكرة Shader في محرك Rust", zh: "Rust 引擎没有着色器缓存", fr: "Pas de cache de shaders dans le moteur Rust", ru: "В движке на Rust нет кэша шейдеров" },
    UiString { key: "gui.font_default", en: "Font: Default", ar: "الخط: الافتراضي", zh: "字体：默认", fr: "Police : Par défaut", ru: "Шрифт: По умолчанию" },
    UiString { key: "gui.font_tip", en: "Does not change the Arabic font", ar: "لا يغير الخط العربي", zh: "不改变阿拉伯文字体", fr: "Ne change pas la police arabe", ru: "Не меняет арабский шрифт" },
    UiString { key: "gui.text_size_small", en: "Text size: Small", ar: "حجم النص: صغير", zh: "文字大小：小", fr: "Taille du texte : Petit", ru: "Размер текста: Мелкий" },
    UiString { key: "gui.text_size_default", en: "Text size: Default", ar: "حجم النص: افتراضي", zh: "文字大小：默认", fr: "Taille du texte : Par défaut", ru: "Размер текста: По умолчанию" },
    UiString { key: "gui.text_size_large", en: "Text size: Large", ar: "حجم النص: كبير", zh: "文字大小：大", fr: "Taille du texte : Grand", ru: "Размер текста: Крупный" },
    UiString { key: "gui.line_spacing_small", en: "Line spacing: Small", ar: "تباعد النص: صغير", zh: "行距：小", fr: "Interligne : Petit", ru: "Межстрочный интервал: Малый" },
    UiString { key: "gui.line_spacing_default", en: "Line spacing: Default", ar: "تباعد النص: افتراضي", zh: "行距：默认", fr: "Interligne : Par défaut", ru: "Межстрочный интервал: По умолчанию" },
    UiString { key: "gui.line_spacing_large", en: "Line spacing: Large", ar: "تباعد النص: كبير", zh: "行距：大", fr: "Interligne : Grand", ru: "Межстрочный интервал: Большой" },
    UiString { key: "gui.tip_row", en: "Tip: if text overflows, reduce the vertical line spacing", ar: "نصيحة: لو النص فاض قلل تباعد النص العمودي", zh: "提示：如果文字溢出，请减小行距", fr: "Astuce : si le texte déborde, réduisez l'interligne vertical", ru: "Совет: если текст не помещается, уменьшите межстрочный интервал" },
    UiString { key: "gui.unit_cps", en: "chars/sec", ar: "حرف/ثانية", zh: "字/秒", fr: "car./s", ru: "симв./с" },
    UiString { key: "gui.unit_seconds", en: "seconds", ar: "ثانية", zh: "秒", fr: "secondes", ru: "секунд" },
    UiString { key: "gui.nothing_here", en: "Nothing here yet", ar: "لا شيء هنا بعد", zh: "这里还没有内容", fr: "Rien ici pour l'instant", ru: "Здесь пока пусто" },
    UiString { key: "gui.history_title_empty", en: "History — Nothing here yet", ar: "السجل — لا شيء هنا بعد", zh: "历史记录 — 这里还没有内容", fr: "Historique — Rien ici pour l'instant", ru: "История — Здесь пока пусто" },
    UiString { key: "gui.history_title", en: "History — {0} lines · Page {1}/{2} (newest at the bottom)", ar: "السجل — {0} سطر · صفحة {1}/{2} (الأحدث في الأسفل)", zh: "历史记录 — {0} 行 · 第 {1}/{2} 页（最新在底部）", fr: "Historique — {0} lignes · Page {1}/{2} (plus récent en bas)", ru: "История — {0} строк · Страница {1}/{2} (новейшие внизу)" },
    UiString { key: "gui.history_page_msg", en: "History — Page {0}/{1}", ar: "السجل — صفحة {0}/{1}", zh: "历史记录 — 第 {0}/{1} 页", fr: "Historique — Page {0}/{1}", ru: "История — Страница {0}/{1}" },
    UiString { key: "gui.older", en: "Older", ar: "الأقدم", zh: "更旧", fr: "Plus ancien", ru: "Старее" },
    UiString { key: "gui.newer", en: "Newer", ar: "الأحدث", zh: "更新", fr: "Plus récent", ru: "Новее" },
    UiString { key: "gui.tutorials", en: "Tutorials", ar: "الشروحات", zh: "游戏教程", fr: "Tutoriels", ru: "Обучение" },
    UiString { key: "gui.controls", en: "Controls", ar: "التحكم", zh: "控制", fr: "Contrôles", ru: "Управление" },
    UiString { key: "gui.help_tutorials_title", en: "Help — Tutorials", ar: "مساعدة — الشروحات", zh: "帮助 — 游戏教程", fr: "Aide — Tutoriels", ru: "Помощь — Обучение" },
    UiString { key: "gui.help_tutorial_title", en: "Help — Tutorial", ar: "مساعدة — شرح", zh: "帮助 — 教程", fr: "Aide — Tutoriel", ru: "Помощь — Обучение" },
    UiString { key: "gui.help_controls_title", en: "Help — Controls", ar: "مساعدة — التحكم", zh: "帮助 — 控制", fr: "Aide — Contrôles", ru: "Помощь — Управление" },
    UiString { key: "gui.all_tutorials", en: "All Tutorials", ar: "كل الشروحات", zh: "全部教程", fr: "Tous les tutoriels", ru: "Все обучения" },
    UiString { key: "gui.tutorial_msg", en: "Tutorials — {0}", ar: "الشروحات — {0}", zh: "游戏教程 — {0}", fr: "Tutoriels — {0}", ru: "Обучение — {0}" },
    UiString { key: "gui.unknown_tutorial", en: "Unknown tutorial: {0}", ar: "شرح غير معروف: {0}", zh: "未知教程：{0}", fr: "Tutoriel inconnu : {0}", ru: "Неизвестное обучение: {0}" },
    UiString { key: "meta.journal", en: "Journal", ar: "المذكرة", zh: "日志", fr: "Journal", ru: "Журнал" },
    UiString { key: "meta.calendar", en: "Calendar", ar: "التقويم", zh: "日历", fr: "Calendrier", ru: "Календарь" },
    UiString { key: "meta.achievements", en: "Achievements", ar: "الإنجازات", zh: "成就", fr: "Succès", ru: "Достижения" },
    UiString { key: "meta.journal_title", en: "Journal — {0} · {1}", ar: "المذكرة — {0} · {1}", zh: "日志 — {0} · {1}", fr: "Journal — {0} · {1}", ru: "Журнал — {0} · {1}" },
    UiString { key: "meta.journal_hub_title", en: "Journal — {0} characters unlocked", ar: "المذكرة — {0} شخصيات مفتوحة", zh: "日志 — 已解锁 {0} 名角色", fr: "Journal — {0} personnages débloqués", ru: "Журнал — Открыто персонажей: {0}" },
    UiString { key: "meta.calendar_title", en: "Calendar — {0} · Day {1} · {2} · {3} · Weather {4}", ar: "التقويم — {0} · اليوم {1} · {2} · {3} · الطقس {4}", zh: "日历 — {0} · 第 {1} 天 · {2} · {3} · 天气 {4}", fr: "Calendrier — {0} · Jour {1} · {2} · {3} · Météo {4}", ru: "Календарь — {0} · День {1} · {2} · {3} · Погода {4}" },
    UiString { key: "meta.achievements_title", en: "Achievements — {0}/{1} ({2})", ar: "الإنجازات — {0}/{1} ({2})", zh: "成就 — {0}/{1}（{2}）", fr: "Succès — {0}/{1} ({2})", ru: "Достижения — {0}/{1} ({2})" },
    UiString { key: "meta.achievements_page_title", en: "Achievements — {0} ({1}/{2})", ar: "الإنجازات — {0} ({1}/{2})", zh: "成就 — {0}（{1}/{2}）", fr: "Succès — {0} ({1}/{2})", ru: "Достижения — {0} ({1}/{2})" },
    UiString { key: "meta.mood", en: "Mood", ar: "المزاج", zh: "心情", fr: "Humeur", ru: "Настроение" },
    UiString { key: "meta.level", en: "Level", ar: "المستوى", zh: "等级", fr: "Niveau", ru: "Уровень" },
    UiString { key: "meta.friendship", en: "Friendship", ar: "الصداقة", zh: "友谊", fr: "Amitié", ru: "Дружба" },
    UiString { key: "meta.reputation", en: "Reputation", ar: "السمعة", zh: "声誉", fr: "Réputation", ru: "Репутация" },
    UiString { key: "meta.house", en: "House", ar: "المنزل", zh: "学院", fr: "Maison", ru: "Факультет" },
    UiString { key: "meta.likes", en: "Likes", ar: "يحب", zh: "喜欢", fr: "Aime", ru: "Любит" },
    UiString { key: "meta.hates", en: "Hates", ar: "يكره", zh: "讨厌", fr: "Déteste", ru: "Ненавидит" },
    UiString { key: "meta.house_row", en: "House: {0}", ar: "المنزل: {0}", zh: "学院：{0}", fr: "Maison : {0}", ru: "Факультет: {0}" },
    UiString { key: "meta.likes_row", en: "Likes: {0}", ar: "يحب: {0}", zh: "喜欢：{0}", fr: "Aime : {0}", ru: "Любит: {0}" },
    UiString { key: "meta.hates_row", en: "Hates: {0}", ar: "يكره: {0}", zh: "讨厌：{0}", fr: "Déteste : {0}", ru: "Ненавидит: {0}" },
    UiString { key: "meta.house_points", en: "House Points", ar: "نقاط المنازل", zh: "学院分数", fr: "Points de maison", ru: "Очки факультета" },
    UiString { key: "meta.overview", en: "Overview", ar: "نظرة عامة", zh: "概述", fr: "Aperçu", ru: "Обзор" },
    UiString { key: "meta.details", en: "Details", ar: "التفاصيل", zh: "详情", fr: "Détails", ru: "Детали" },
    UiString { key: "meta.mood_tip", en: "The higher the number, the worse the mood", ar: "كلما ارتفع الرقم ساء المزاج", zh: "数字越高，心情越差", fr: "Plus le nombre est élevé, pire est l'humeur", ru: "Чем выше число, тем хуже настроение" },
    UiString { key: "meta.goal", en: "{0} — goal {1}", ar: "{0} — الهدف {1}", zh: "{0} — 目标 {1}", fr: "{0} — objectif {1}", ru: "{0} — цель {1}" },
    UiString { key: "meta.category.general", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "meta.category.progression", en: "Progression", ar: "التقدم", zh: "进度", fr: "Progression", ru: "Прогресс" },
    UiString { key: "meta.category.events", en: "Events", ar: "الأحداث", zh: "事件", fr: "Événements", ru: "События" },
    UiString { key: "meta.category.secrets", en: "Secrets", ar: "الأسرار", zh: "秘密", fr: "Secrets", ru: "Секреты" },
    UiString { key: "meta.ach_unlocked", en: "Achievement unlocked: {0}", ar: "فتح إنجاز: {0}", zh: "成就已解锁：{0}", fr: "Succès débloqué : {0}", ru: "Достижение открыто: {0}" },
    UiString { key: "meta.ach_already", en: "Achievement already unlocked: {0}", ar: "الإنجاز مفتوح أصلًا: {0}", zh: "成就已解锁：{0}", fr: "Succès déjà débloqué : {0}", ru: "Достижение уже открыто: {0}" },
    UiString { key: "meta.ach_locked", en: "Achievement locked: {0}", ar: "أغلق إنجاز: {0}", zh: "成就已锁定：{0}", fr: "Succès verrouillé : {0}", ru: "Достижение закрыто: {0}" },
    UiString { key: "meta.ach_unknown", en: "Unknown achievement: {0}", ar: "إنجاز غير معروف: {0}", zh: "未知成就：{0}", fr: "Succès inconnu : {0}", ru: "Неизвестное достижение: {0}" },
    UiString { key: "meta.unknown_effect", en: "Unknown effect: {0}", ar: "تأثير غير معروف: {0}", zh: "未知效果：{0}", fr: "Effet inconnu : {0}", ru: "Неизвестный эффект: {0}" },
    UiString { key: "meta.skip_title", en: "{0} — Skip", ar: "{0} — تخطي", zh: "{0} — 跳过", fr: "{0} — Passer", ru: "{0} — Пропустить" },
    UiString { key: "meta.skip_win_instant", en: "Skip — Instant Win", ar: "تخطي — فوز فوري", zh: "跳过 — 立即获胜", fr: "Passer — Victoire immédiate", ru: "Пропустить — Мгновенная победа" },
    UiString { key: "meta.skip_win_tip", en: "Ends the duel with your win and continues the scene", ar: "ينهي المبارزة بفوزك ويكمل المشهد", zh: "以你的胜利结束决斗并继续剧情", fr: "Termine le duel par votre victoire et continue la scène", ru: "Завершает дуэль вашей победой и продолжает сцену" },
    UiString { key: "meta.skip_lose", en: "Skip — Lose", ar: "تخطي — خسارة", zh: "跳过 — 失败", fr: "Passer — Défaite", ru: "Пропустить — Поражение" },
    UiString { key: "meta.skip_lose_tip", en: "Ends the duel with your loss", ar: "ينهي المبارزة بخسارتك", zh: "以你的失败结束决斗", fr: "Termine le duel par votre défaite", ru: "Завершает дуэль вашим поражением" },
    UiString { key: "meta.attack_round", en: "Attack (one round)", ar: "هجوم (جولة واحدة)", zh: "攻击（一回合）", fr: "Attaquer (un tour)", ru: "Атака (один раунд)" },
    UiString { key: "meta.defend_round", en: "Defend (one round)", ar: "دفاع (جولة واحدة)", zh: "防御（一回合）", fr: "Défendre (un tour)", ru: "Защита (один раунд)" },
    UiString { key: "meta.withdraw_room", en: "Withdraw to the Room", ar: "انسحاب إلى الغرفة", zh: "撤回房间", fr: "Se retirer dans la pièce", ru: "Отступить в комнату" },
    UiString { key: "meta.skip_solved", en: "Skip — Solved the Puzzle", ar: "تخطي — حللت اللغز", zh: "跳过 — 已解开谜题", fr: "Passer — Puzzle résolu", ru: "Пропустить — Головоломка решена" },
    UiString { key: "meta.skip_solved_tip", en: "Continues the scene as if you solved the puzzle", ar: "يكمل المشهد كما لو حللت اللغز", zh: "如同解开谜题一样继续剧情", fr: "Continue la scène comme si le puzzle était résolu", ru: "Продолжает сцену, как будто головоломка решена" },
    UiString { key: "meta.skip_forced", en: "Skip — Force It Open", ar: "تخطي — افتحه بالقوة", zh: "跳过 — 强行打开", fr: "Passer — Forcer l'ouverture", ru: "Пропустить — Открыть силой" },
    UiString { key: "meta.close_later", en: "Close — Maybe Later", ar: "إغلاق — ربما لاحقًا", zh: "关闭 — 以后再说", fr: "Fermer — Plus tard peut-être", ru: "Закрыть — Может, позже" },
    UiString { key: "meta.mirror_close", en: "Close the Mirror", ar: "إغلاق المرآة", zh: "关闭镜子", fr: "Fermer le miroir", ru: "Закрыть зеркало" },
    UiString { key: "meta.mirror_replay_tip", en: "Scene replay is unavailable here", ar: "إعادة المشاهد مش متاحة هنا", zh: "此处无法回放场景", fr: "Relecture des scènes indisponible ici", ru: "Повтор сцен здесь недоступен" },
    UiString { key: "meta.skip_win", en: "Skip — Win", ar: "تخطي — فوز", zh: "跳过 — 获胜", fr: "Passer — Victoire", ru: "Пропустить — Победа" },
    UiString { key: "meta.cancel_duel", en: "Cancel the Duel", ar: "إلغاء المبارزة", zh: "取消决斗", fr: "Annuler le duel", ru: "Отменить дуэль" },
    UiString { key: "shop.item_store_title", en: "Weasley Store", ar: "متجر ويزلي", zh: "韦斯莱商店", fr: "Boutique Weasley", ru: "Магазин Уизли" },
    UiString { key: "shop.clothing_store_title", en: "Clothing Store", ar: "متجر الملابس", zh: "服装店", fr: "Boutique de vêtements", ru: "Магазин одежды" },
    UiString { key: "shop.inventory_title", en: "Bag", ar: "الحقيبة", zh: "背包", fr: "Sac", ru: "Сумка" },
    UiString { key: "shop.wardrobe_title", en: "Wardrobe", ar: "خزانة الملابس", zh: "衣柜", fr: "Garde-robe", ru: "Гардероб" },
    UiString { key: "shop.clothes", en: "Clothes", ar: "الملابس", zh: "衣服", fr: "Vêtements", ru: "Одежда" },
    UiString { key: "shop.use_label", en: "Use: {0}", ar: "استخدم: {0}", zh: "使用：{0}", fr: "Utiliser : {0}", ru: "Использовать: {0}" },
    UiString { key: "shop.sell_label", en: "Sell (+{0})", ar: "بيع (+{0})", zh: "出售 (+{0})", fr: "Vendre (+{0})", ru: "Продать (+{0})" },
    UiString { key: "shop.give_label", en: "Give to {0}: {1}", ar: "اعطي {0}: {1}", zh: "给{0}：{1}", fr: "Donner à {0} : {1}", ru: "Дать {0}: {1}" },
    UiString { key: "shop.brew_label", en: "Brew: {0}", ar: "حضّر: {0}", zh: "酿造：{0}", fr: "Préparer : {0}", ru: "Сварить: {0}" },
    UiString { key: "shop.brewing_title", en: "Potion Brewing Station", ar: "محطة تحضير الجرعات", zh: "魔药酿造站", fr: "Poste de préparation de potions", ru: "Станция зельеварения" },
    UiString { key: "shop.exit_line", en: "Come back any time!", ar: "تعالى تاني في أي وقت!", zh: "随时再来！", fr: "Revenez quand vous voulez !", ru: "Заходите ещё в любое время!" },
    UiString { key: "shop.delivery_days", en: "Delivery in {0} days", ar: "التوصيل بعد {0} يوم", zh: "{0} 天后送达", fr: "Livraison dans {0} jours", ru: "Доставка через {0} дн." },
    UiString { key: "shop.not_enough_gold", en: "You don't have enough gold.", ar: "معكش دهب كفاية.", zh: "你的金币不够。", fr: "Vous n'avez pas assez d'or.", ru: "У вас не хватает золота." },
    UiString { key: "shop.not_enough_tokens", en: "You don't have enough tokens.", ar: "معكش عملات كفاية.", zh: "你的代币不够。", fr: "Vous n'avez pas assez de jetons.", ru: "У вас не хватает токенов." },
    UiString { key: "shop.sold_out", en: "Sold out!", ar: "خلص!", zh: "卖完了！", fr: "Épuisé !", ru: "Распродано!" },
    UiString { key: "shop.level_too_low", en: "Level too low.", ar: "المستوى قليل.", zh: "等级太低。", fr: "Niveau trop bas.", ru: "Слишком низкий уровень." },
    UiString { key: "shop.hair_cannot_be_removed", en: "Hair cannot be removed.", ar: "الشعر مبيتقلعش.", zh: "头发不能摘下。", fr: "Les cheveux ne peuvent pas être retirés.", ru: "Волосы нельзя снять." },
    UiString { key: "shop.cart_full", en: "The cart is full (5 max).", ar: "العربية مليانة (٥ بالكتير).", zh: "购物车已满（最多 5 件）。", fr: "Le panier est plein (5 max).", ru: "Корзина полна (макс. 5)." },
    UiString { key: "shop.title_currency", en: "{0} — Gold {1} · Tokens {2}", ar: "{0} — ذهب {1} · توكن {2}", zh: "{0} — 金币 {1} · 代币 {2}", fr: "{0} — Or {1} · Jetons {2}", ru: "{0} — Золото {1} · Токены {2}" },
    UiString { key: "shop.title_currency_msg", en: "{0} — Gold {1} · Tokens {2} · {3}", ar: "{0} — ذهب {1} · توكن {2} · {3}", zh: "{0} — 金币 {1} · 代币 {2} · {3}", fr: "{0} — Or {1} · Jetons {2} · {3}", ru: "{0} — Золото {1} · Токены {2} · {3}" },
    UiString { key: "shop.parcel_arrived", en: "Clothing parcel arrived ({0})", ar: "وصل طرد الملابس ({0})", zh: "服装包裹已送达（{0}）", fr: "Colis de vêtements arrivé ({0})", ru: "Прибыла посылка с одеждой ({0})" },
    UiString { key: "mg.duel_title", en: "Snape Duel", ar: "مبارزة سناب", zh: "斯内普决斗", fr: "Duel contre Rogue", ru: "Дуэль со Снейпом" },
    UiString { key: "mg.puzzle_title", en: "Sliding Tiles Puzzle", ar: "لغز البلاطات", zh: "滑动拼图", fr: "Puzzle coulissant", ru: "Пятнашки" },
    UiString { key: "mg.card_title", en: "Card Duel", ar: "مبارزة الكروت", zh: "卡牌决斗", fr: "Duel de cartes", ru: "Карточная дуэль" },
    UiString { key: "mg.deck_title", en: "Deck Builder", ar: "منشئ المجموعة", zh: "卡组构建", fr: "Créateur de deck", ru: "Конструктор колоды" },
    UiString { key: "mg.lootbox_title", en: "Card Pack", ar: "حزمة الكروت", zh: "卡包", fr: "Paquet de cartes", ru: "Набор карт" },
    UiString { key: "mg.mirror_title", en: "Mirror of Erised", ar: "مرآة إريسيد", zh: "厄里斯魔镜", fr: "Miroir du Riséd", ru: "Зеркало Еиналеж" },
    UiString { key: "mg.attack", en: "Attack", ar: "هجوم", zh: "攻击", fr: "Attaquer", ru: "Атака" },
    UiString { key: "mg.attack_tip", en: "Hit Snape with a spell", ar: "اضرب سناب بتعويذة", zh: "用咒语攻击斯内普", fr: "Frappez Rogue avec un sort", ru: "Ударьте Снейпа заклинанием" },
    UiString { key: "mg.defend", en: "Defend", ar: "دفاع", zh: "防御", fr: "Défendre", ru: "Защита" },
    UiString { key: "mg.defend_tip", en: "A shield that blocks the next attack", ar: "درع يصد الهجوم الجاي", zh: "抵挡下一次攻击的护盾", fr: "Un bouclier qui bloque la prochaine attaque", ru: "Щит, блокирующий следующую атаку" },
    UiString { key: "mg.potion", en: "Healing Potion", ar: "جرعة علاج", zh: "治疗药水", fr: "Potion de soin", ru: "Лечебное зелье" },
    UiString { key: "mg.potion_tip", en: "Restore 300 HP", ar: "استعيد 300 صحة", zh: "恢复 300 点生命", fr: "Restaure 300 PV", ru: "Восстанавливает 300 здоровья" },
    UiString { key: "mg.tease", en: "Tease", ar: "استفزاز", zh: "挑衅", fr: "Provoquer", ru: "Дразнить" },
    UiString { key: "mg.tease_tip", en: "Only once per duel", ar: "مرة واحدة بس في المبارزة", zh: "每场决斗只能用一次", fr: "Une seule fois par duel", ru: "Только раз за дуэль" },
    UiString { key: "mg.tease_used", en: "Tease (used)", ar: "استفزاز (استُخدم)", zh: "挑衅（已用）", fr: "Provoquer (utilisé)", ru: "Дразнить (использовано)" },
    UiString { key: "mg.skip_win", en: "Skip — Win", ar: "تخطي — فوز", zh: "跳过 — 获胜", fr: "Passer — Victoire", ru: "Пропустить — Победа" },
    UiString { key: "mg.skip_lose", en: "Skip — Lose", ar: "تخطي — خسارة", zh: "跳过 — 失败", fr: "Passer — Défaite", ru: "Пропустить — Поражение" },
    UiString { key: "mg.withdraw", en: "Withdraw", ar: "انسحاب", zh: "撤退", fr: "Se retirer", ru: "Отступить" },
    UiString { key: "mg.back_to_room_tip", en: "Back to the main room", ar: "ارجع للغرفة الرئيسية", zh: "回到主房间", fr: "Retour à la pièce principale", ru: "Назад в главную комнату" },
    UiString { key: "mg.tile_tip", en: "Slide the tile into the empty space", ar: "حرّك البلاطة للمكان الفاضي", zh: "把方块滑到空格", fr: "Glissez la tuile dans l'espace vide", ru: "Сдвиньте плитку на пустое место" },
    UiString { key: "mg.hint", en: "Hint", ar: "تلميح", zh: "提示", fr: "Indice", ru: "Подсказка" },
    UiString { key: "mg.shuffle", en: "Shuffle Again", ar: "خلط جديد", zh: "重新洗牌", fr: "Mélanger à nouveau", ru: "Перемешать" },
    UiString { key: "mg.force_open", en: "Force It Open", ar: "افتحه بالقوة", zh: "强行打开", fr: "Forcer l'ouverture", ru: "Открыть силой" },
    UiString { key: "mg.force_open_tip", en: "After 75 tries", ar: "بعد 75 محاولة", zh: "75 次尝试后", fr: "Après 75 essais", ru: "После 75 попыток" },
    UiString { key: "mg.skip_solved", en: "Skip — Solve", ar: "تخطي — حل", zh: "跳过 — 解开", fr: "Passer — Résoudre", ru: "Пропустить — Решить" },
    UiString { key: "mg.maybe_later", en: "Maybe later", ar: "ربما لاحقًا", zh: "以后再说", fr: "Plus tard peut-être", ru: "Может, позже" },
    UiString { key: "mg.card", en: "Card", ar: "كارت", zh: "卡牌", fr: "Carte", ru: "Карта" },
    UiString { key: "mg.card_values_tip", en: "Card values: top/bottom/left/right", ar: "قيم الكارت: فوق/تحت/شمال/يمين", zh: "卡牌数值：上/下/左/右", fr: "Valeurs de la carte : haut/bas/gauche/droite", ru: "Значения карты: верх/низ/лево/право" },
    UiString { key: "mg.empty", en: "Empty", ar: "فارغ", zh: "空", fr: "Vide", ru: "Пусто" },
    UiString { key: "mg.place_tip", en: "Place the selected card here", ar: "حط الكارت المختار هنا", zh: "把选中的卡放在这里", fr: "Placez la carte sélectionnée ici", ru: "Положите выбранную карту сюда" },
    UiString { key: "mg.enemy_card", en: "Enemy Card", ar: "كارت الخصم", zh: "敌方卡牌", fr: "Carte ennemie", ru: "Карта противника" },
    UiString { key: "mg.enemy_cards_tip", en: "The enemy's cards", ar: "كروت الخصم", zh: "敌方的卡牌", fr: "Les cartes de l'ennemi", ru: "Карты противника" },
    UiString { key: "mg.new_match", en: "New Match", ar: "مباراة جديدة", zh: "新对局", fr: "Nouveau match", ru: "Новый матч" },
    UiString { key: "mg.slot", en: "Slot", ar: "خانة", zh: "槽位", fr: "Emplacement", ru: "Слот" },
    UiString { key: "mg.deck_select_tip", en: "Pick a card to swap into your deck", ar: "اختر كارت عشان تبدله في مجموعتك", zh: "选择一张卡换入你的卡组", fr: "Choisissez une carte à mettre dans votre deck", ru: "Выберите карту, чтобы добавить в колоду" },
    UiString { key: "mg.deck_slot_tip", en: "Put the selected card in this slot", ar: "حط الكارت المختار في الخانة دي", zh: "把选中的卡放入此槽位", fr: "Mettez la carte sélectionnée dans cet emplacement", ru: "Положите выбранную карту в этот слот" },
    UiString { key: "mg.gallery_tip", en: "Card gallery", ar: "معرض الكروت", zh: "卡牌画廊", fr: "Galerie de cartes", ru: "Галерея карт" },
    UiString { key: "mg.prev_page", en: "Previous Page", ar: "الصفحة اللي فاتت", zh: "上一页", fr: "Page précédente", ru: "Предыдущая страница" },
    UiString { key: "mg.next_page", en: "Next Page", ar: "الصفحة الجاية", zh: "下一页", fr: "Page suivante", ru: "Следующая страница" },
    UiString { key: "mg.gallery", en: "Gallery", ar: "المعرض", zh: "画廊", fr: "Galerie", ru: "Галерея" },
    UiString { key: "mg.guide", en: "Guide", ar: "الدليل", zh: "指南", fr: "Guide", ru: "Руководство" },
    UiString { key: "mg.guide_tip", en: "Card game guide", ar: "شرح لعبة الكروت", zh: "卡牌游戏说明", fr: "Guide du jeu de cartes", ru: "Руководство по карточной игре" },
    UiString { key: "mg.loot_card_tip", en: "A card from the pack", ar: "كارت من الحزمة", zh: "卡包中的一张卡", fr: "Une carte du paquet", ru: "Карта из набора" },
    UiString { key: "mg.open_pack", en: "Open Pack", ar: "افتح حزمة", zh: "打开卡包", fr: "Ouvrir un paquet", ru: "Открыть набор" },
    UiString { key: "mg.open_pack_count", en: "Open Pack ({0})", ar: "افتح حزمة ({0})", zh: "打开卡包（{0}）", fr: "Ouvrir un paquet ({0})", ru: "Открыть набор ({0})" },
    UiString { key: "mg.pack_tip", en: "5 cards per pack", ar: "5 كروت في الحزمة", zh: "每包 5 张卡", fr: "5 cartes par paquet", ru: "5 карт в наборе" },
    UiString { key: "mg.enough", en: "That's Enough", ar: "كفاية كده", zh: "够了", fr: "Ça suffit", ru: "Хватит" },
    UiString { key: "mg.play", en: "Play", ar: "تشغيل", zh: "播放", fr: "Lire", ru: "Играть" },
    UiString { key: "mg.play_label", en: "Play: {0}", ar: "تشغيل: {0}", zh: "播放：{0}", fr: "Lire : {0}", ru: "Играть: {0}" },
    UiString { key: "mg.new_label", en: "New · {0}", ar: "جديد · {0}", zh: "新 · {0}", fr: "Nouveau · {0}", ru: "Новое · {0}" },
    UiString { key: "mg.scene_locked", en: "Scene still locked", ar: "مشهد مقفول لسه", zh: "场景仍未解锁", fr: "Scène encore verrouillée", ru: "Сцена ещё закрыта" },
    UiString { key: "mg.unknown_effect", en: "Unknown minigame effect: {0}", ar: "تأثير لعبة مصغرة غير معروف: {0}", zh: "未知小游戏效果：{0}", fr: "Effet de mini-jeu inconnu : {0}", ru: "Неизвестный эффект мини-игры: {0}" },
    UiString { key: "mg.duel_tease_refused", en: "I won't do that again… choose another move", ar: "مش هعمل كده تاني أبدًا… اختر حركة تانية", zh: "我不会再那样做了…选择其他招式", fr: "Je ne ferai plus ça… choisissez un autre coup", ru: "Больше так не буду… выберите другой ход" },
    UiString { key: "mg.duel_tease", en: "You teased Snape! He is furious and will attack", ar: "استفزيت سناب! غضب جدًا وهيهاجم", zh: "你挑衅了斯内普！他怒不可遏，将要攻击", fr: "Vous avez provoqué Rogue ! Furieux, il va attaquer", ru: "Вы поддразнили Снейпа! Он в ярости и атакует" },
    UiString { key: "mg.duel_no_potions", en: "You have no healing potions! Choose another move", ar: "مفيش جرعات علاج معاك! اختر حركة تانية", zh: "你没有治疗药水了！选择其他招式", fr: "Vous n'avez plus de potions de soin ! Choisissez un autre coup", ru: "У вас нет лечебных зелий! Выберите другой ход" },
    UiString { key: "mg.duel_potion", en: "You drank a healing potion (+{0} HP)", ar: "شربت جرعة علاج (+{0} صحة)", zh: "你喝下治疗药水（+{0} 生命）", fr: "Vous buvez une potion de soin (+{0} PV)", ru: "Вы выпили лечебное зелье (+{0} здоровья)" },
    UiString { key: "mg.duel_defend", en: "You raised your magic shield", ar: "رفعت درعك السحري", zh: "你举起了魔法护盾", fr: "Vous levez votre bouclier magique", ru: "Вы подняли магический щит" },
    UiString { key: "mg.duel_attack_blocked", en: "Your attack was blocked by Snape's shield (0 damage) — defend or tease him to open his guard", ar: "هجومك اتصدى بدرع سناب (0 ضرر) — دافع أو استفزه عشان يفتح دفاعه", zh: "你的攻击被斯内普的护盾挡下（0 伤害）— 防御或挑衅他来打开防线", fr: "Votre attaque est bloquée par le bouclier de Rogue (0 dégât) — défendez-vous ou provoquez-le pour ouvrir sa garde", ru: "Ваша атака заблокирована щитом Снейпа (0 урона) — защищайтесь или поддразните его, чтобы открыть оборону" },
    UiString { key: "mg.duel_attack_hit", en: "You attacked Snape (-{0} HP)", ar: "هجمت على سناب (-{0} صحة)", zh: "你攻击了斯内普（-{0} 生命）", fr: "Vous attaquez Rogue (-{0} PV)", ru: "Вы атаковали Снейпа (-{0} здоровья)" },
    UiString { key: "mg.duel_won_suffix", en: "{0} — Snape is down! You won the duel", ar: "{0} — سناب وقع! كسبت المبارزة", zh: "{0} — 斯内普倒下了！你赢得了决斗", fr: "{0} — Rogue est à terre ! Vous gagnez le duel", ru: "{0} — Снейп упал! Вы выиграли дуэль" },
    UiString { key: "mg.duel_hand_hit", en: " · The magic hand hit you (-{0} HP)", ar: " · اليد السحرية ضربتك (-{0} صحة)", zh: " · 魔法之手击中了你（-{0} 生命）", fr: " · La main magique vous frappe (-{0} PV)", ru: " · Магическая рука ударила вас (-{0} здоровья)" },
    UiString { key: "mg.duel_snape_blocked", en: " · Snape's attack bounced off your shield (0 damage)", ar: " · هجوم سناب ارتد عن درعك (0 ضرر)", zh: " · 斯内普的攻击被你的护盾弹开（0 伤害）", fr: " · L'attaque de Rogue rebondit sur votre bouclier (0 dégât)", ru: " · Атака Снейпа отскочила от вашего щита (0 урона)" },
    UiString { key: "mg.duel_snape_hit", en: " · Snape attacked you (-{0} HP)", ar: " · سناب هجم عليك (-{0} صحة)", zh: " · 斯内普攻击了你（-{0} 生命）", fr: " · Rogue vous attaque (-{0} PV)", ru: " · Снейп атаковал вас (-{0} здоровья)" },
    UiString { key: "mg.duel_snape_shield", en: " · Snape raised his shield", ar: " · سناب رفع درعه", zh: " · 斯内普举起了护盾", fr: " · Rogue lève son bouclier", ru: " · Снейп поднял щит" },
    UiString { key: "mg.duel_snape_pentagram", en: " · Snape drew a magic pentagram — your next attack is stronger, but the hand is coming", ar: " · سناب رسم نجمة سحرية — هجومك الجاي أقوى بس اليد جاية", zh: " · 斯内普画出魔法五芒星 — 你的下一次攻击更强，但魔法之手要来了", fr: " · Rogue trace un pentagramme magique — votre prochaine attaque sera plus forte, mais la main arrive", ru: " · Снейп начертил магическую пентаграмму — ваша следующая атака сильнее, но рука уже идёт" },
    UiString { key: "mg.duel_lost_suffix", en: " — You are down! You lost the duel", ar: " — وقعت! خسرت المبارزة", zh: " — 你倒下了！你输掉了决斗", fr: " — Vous êtes à terre ! Vous perdez le duel", ru: " — Вы упали! Вы проиграли дуэль" },
    UiString { key: "mg.duel_unknown_move", en: "Unknown duel move", ar: "حركة مبارزة غير معروفة", zh: "未知的决斗招式", fr: "Coup de duel inconnu", ru: "Неизвестный ход дуэли" },
    UiString { key: "mg.duel_title_live", en: "Snape Duel — Round {0} · Your HP {1}/{2} · Snape {3}/{4} · Potions {5}", ar: "مبارزة سناب — جولة {0} · صحتك {1}/{2} · سناب {3}/{4} · جرعات {5}", zh: "斯内普决斗 — 第 {0} 回合 · 你的生命 {1}/{2} · 斯内普 {3}/{4} · 药水 {5}", fr: "Duel contre Rogue — Manche {0} · Vos PV {1}/{2} · Rogue {3}/{4} · Potions {5}", ru: "Дуэль со Снейпом — Раунд {0} · Ваше здоровье {1}/{2} · Снейп {3}/{4} · Зелья {5}" },
    UiString { key: "mg.duel_pentagram_mark", en: " · Magic pentagram!", ar: " · نجمة سحرية!", zh: " · 魔法五芒星！", fr: " · Pentagramme magique !", ru: " · Магическая пентаграмма!" },
    UiString { key: "mg.duel_shielded_mark", en: " · Snape is shielded", ar: " · سناب متدرع", zh: " · 斯内普有护盾", fr: " · Rogue est protégé", ru: " · Снейп под щитом" },
    UiString { key: "mg.attack_label", en: "Attack ({0})", ar: "هجوم ({0})", zh: "攻击（{0}）", fr: "Attaquer ({0})", ru: "Атака ({0})" },
    UiString { key: "mg.potion_label", en: "Healing Potion (+{0}) ×{1}", ar: "جرعة علاج (+{0}) ×{1}", zh: "治疗药水（+{0}）×{1}", fr: "Potion de soin (+{0}) ×{1}", ru: "Лечебное зелье (+{0}) ×{1}" },
    UiString { key: "mg.puzzle_hint_on", en: "Hint on — correct tiles are highlighted", ar: "التلميح شغال — البلاطات الصح مميزة", zh: "提示已开 — 正确方块已高亮", fr: "Indice activé — les tuiles correctes sont surlignées", ru: "Подсказка включена — правильные плитки подсвечены" },
    UiString { key: "mg.puzzle_hint_off", en: "Hint off", ar: "التلميح اتقفل", zh: "提示已关", fr: "Indice désactivé", ru: "Подсказка выключена" },
    UiString { key: "mg.puzzle_shuffled", en: "Tiles shuffled again", ar: "خلطت البلاطات من جديد", zh: "方块已重新打乱", fr: "Tuiles mélangées à nouveau", ru: "Плитки перемешаны заново" },
    UiString { key: "mg.puzzle_unknown_move", en: "Unknown puzzle move", ar: "حركة لغز غير معروفة", zh: "未知的拼图操作", fr: "Coup de puzzle inconnu", ru: "Неизвестный ход головоломки" },
    UiString { key: "mg.puzzle_not_adjacent", en: "That tile is not next to the empty space", ar: "البلاطة دي مش جنب المكان الفاضي", zh: "那块方块不在空格旁边", fr: "Cette tuile n'est pas à côté de l'espace vide", ru: "Эта плитка не рядом с пустым местом" },
    UiString { key: "mg.puzzle_solved", en: "You solved the puzzle!", ar: "حللت اللغز!", zh: "你解开了拼图！", fr: "Vous avez résolu le puzzle !", ru: "Вы решили головоломку!" },
    UiString { key: "mg.puzzle_correct", en: "Correct tiles: {0}/15", ar: "بلاطات صح: {0}/15", zh: "正确方块：{0}/15", fr: "Tuiles correctes : {0}/15", ru: "Правильных плиток: {0}/15" },
    UiString { key: "mg.puzzle_title_live", en: "Sliding Tiles Puzzle — Arrange 1..15 · Tries {0} · Correct {1}/15{2}", ar: "لغز البلاطات — رتّب 1..15 · محاولات {0} · صح {1}/15{2}", zh: "滑动拼图 — 排列 1..15 · 尝试 {0} · 正确 {1}/15{2}", fr: "Puzzle coulissant — Rangez 1..15 · Essais {0} · Correct {1}/15{2}", ru: "Пятнашки — Расставьте 1..15 · Попыток {0} · Верно {1}/15{2}" },
    UiString { key: "mg.puzzle_force_mark", en: " · You can force it open", ar: " · تقدر تفتحه بالقوة", zh: " · 你可以强行打开", fr: " · Vous pouvez forcer l'ouverture", ru: " · Можно открыть силой" },
    UiString { key: "mg.card_new_match", en: "New card match", ar: "مباراة كروت جديدة", zh: "新的卡牌对局", fr: "Nouveau match de cartes", ru: "Новый карточный матч" },
    UiString { key: "mg.card_versus", en: " against {0}", ar: " ضد {0}", zh: " 对战 {0}", fr: " contre {0}", ru: " против {0}" },
    UiString { key: "mg.card_enemy_first", en: " — the enemy starts", ar: " — الخصم بدأ", zh: " — 对手先手", fr: " — l'ennemi commence", ru: " — противник ходит первым" },
    UiString { key: "mg.card_pick", en: " — pick a card", ar: " — اختر كارت", zh: " — 选择一张卡", fr: " — choisissez une carte", ru: " — выберите карту" },
    UiString { key: "mg.card_unknown", en: "Unknown card", ar: "كارت غير معروف", zh: "未知卡牌", fr: "Carte inconnue", ru: "Неизвестная карта" },
    UiString { key: "mg.card_none_here", en: "No card here", ar: "مفيش كارت هنا", zh: "这里没有卡", fr: "Aucune carte ici", ru: "Здесь нет карты" },
    UiString { key: "mg.card_deselected", en: "Selection cancelled", ar: "لغيت الاختيار", zh: "已取消选择", fr: "Sélection annulée", ru: "Выбор отменён" },
    UiString { key: "mg.deck_selected", en: "You picked {0} (spare copies {1}) — tap a slot in your deck", ar: "اخترت {0} (نسخ فاضية {1}) — اضغط خانة في مجموعتك", zh: "你选择了 {0}（备用副本 {1}）— 点击卡组中的槽位", fr: "Vous avez choisi {0} (copies libres {1}) — touchez un emplacement de votre deck", ru: "Вы выбрали {0} (свободных копий {1}) — нажмите слот в колоде" },
    UiString { key: "mg.slot_unknown", en: "Unknown slot", ar: "خانة غير معروفة", zh: "未知槽位", fr: "Emplacement inconnu", ru: "Неизвестный слот" },
    UiString { key: "mg.deck_pick_first", en: "Pick a card from your collection first", ar: "اختر كارت من مجموعتك الأول", zh: "先从收藏中选择一张卡", fr: "Choisissez d'abord une carte de votre collection", ru: "Сначала выберите карту из коллекции" },
    UiString { key: "mg.deck_placed", en: "You put {0} in slot {1}", ar: "حطيت {0} في الخانة {1}", zh: "你把 {0} 放入槽位 {1}", fr: "Vous mettez {0} dans l'emplacement {1}", ru: "Вы положили {0} в слот {1}" },
    UiString { key: "mg.deck_no_spare", en: "No spare copy of that card — it is already in the deck", ar: "مفيش نسخة فاضية من الكارت ده — هو أصلًا في المجموعة", zh: "那张卡没有备用副本 — 它已在卡组中", fr: "Aucune copie libre de cette carte — elle est déjà dans le deck", ru: "Свободной копии этой карты нет — она уже в колоде" },
    UiString { key: "mg.loot_hint", en: "Tap Open Pack to reveal 5 cards", ar: "اضغط افتح حزمة عشان تكشف 5 كروت", zh: "点击打开卡包来揭示 5 张卡", fr: "Touchez Ouvrir un paquet pour révéler 5 cartes", ru: "Нажмите «Открыть набор», чтобы открыть 5 карт" },
    UiString { key: "mg.loot_none", en: "You have no card packs", ar: "مفيش حزم كروت معاك", zh: "你没有卡包", fr: "Vous n'avez aucun paquet de cartes", ru: "У вас нет наборов карт" },
    UiString { key: "mg.loot_opened", en: "You opened a pack: {0} ({1} new) · packs left {2}", ar: "فتحت حزمة: {0} ({1} جديد) · حزم باقية {2}", zh: "你打开了一个卡包：{0}（{1} 张新卡）· 剩余卡包 {2}", fr: "Vous ouvrez un paquet : {0} ({1} nouvelles) · paquets restants {2}", ru: "Вы открыли набор: {0} ({1} новых) · осталось наборов {2}" },
    UiString { key: "mg.card_not_in_hand", en: "That card is not in your hand", ar: "الكارت ده مش في إيدك", zh: "那张卡不在你手中", fr: "Cette carte n'est pas dans votre main", ru: "Этой карты нет у вас в руке" },
    UiString { key: "mg.card_selected", en: "You picked {0} — tap an empty cell on the board", ar: "اخترت {0} — اضغط خانة فاضية في اللوحة", zh: "你选择了 {0} — 点击棋盘上的空格", fr: "Vous avez choisi {0} — touchez une case vide du plateau", ru: "Вы выбрали {0} — нажмите пустую ячейку на поле" },
    UiString { key: "mg.card_deselected2", en: "Card selection cancelled", ar: "لغيت اختيار الكارت", zh: "已取消选择卡牌", fr: "Sélection de carte annulée", ru: "Выбор карты отменён" },
    UiString { key: "mg.card_pick_first", en: "Pick a card from your hand first", ar: "اختر كارت من إيدك الأول", zh: "先从手牌中选择一张卡", fr: "Choisissez d'abord une carte de votre main", ru: "Сначала выберите карту из руки" },
    UiString { key: "mg.cell_not_empty", en: "That cell is not empty", ar: "الخانة دي مش فاضية", zh: "那个格子不为空", fr: "Cette case n'est pas vide", ru: "Эта ячейка не пуста" },
    UiString { key: "mg.card_placed_flips", en: "You placed the card and flipped {0} cards to your side", ar: "حطيت الكارت وقلبت {0} كارت لصالحك", zh: "你放下卡牌并翻转了 {0} 张卡到你这边", fr: "Vous placez la carte et retournez {0} cartes de votre côté", ru: "Вы положили карту и перевернули {0} карт на свою сторону" },
    UiString { key: "mg.card_placed", en: "You placed the card", ar: "حطيت الكارت", zh: "你放下了卡牌", fr: "Vous placez la carte", ru: "Вы положили карту" },
    UiString { key: "mg.card_enemy_played", en: " · The enemy played {0}", ar: " · الخصم لعب {0}", zh: " · 对手打出了 {0}", fr: " · L'ennemi joue {0}", ru: " · Противник сыграл {0}" },
    UiString { key: "mg.card_enemy_flips", en: " and flipped {0} cards", ar: " وقلب {0} كارت", zh: " 并翻转了 {0} 张卡", fr: " et retourne {0} cartes", ru: " и перевернул {0} карт" },
    UiString { key: "mg.card_sudden_death", en: "{0} · Draw! Sudden death — cards return to hand, play again", ar: "{0} · تعادل! موت مفاجئ — الكروت رجعت للإيد، العب تاني", zh: "{0} · 平局！突然死亡 — 卡牌回到手中，再来一局", fr: "{0} · Égalité ! Mort subite — les cartes reviennent en main, rejouez", ru: "{0} · Ничья! Внезапная смерть — карты возвращаются в руку, играйте снова" },
    UiString { key: "mg.card_unknown_move", en: "Unknown card move", ar: "حركة كروت غير معروفة", zh: "未知的卡牌操作", fr: "Coup de cartes inconnu", ru: "Неизвестный карточный ход" },
    UiString { key: "mg.card_win", en: "You won the card duel!", ar: "كسبت مبارزة الكروت!", zh: "你赢得了卡牌决斗！", fr: "Vous gagnez le duel de cartes !", ru: "Вы выиграли карточную дуэль!" },
    UiString { key: "mg.card_loss", en: "You lost the card duel…", ar: "خسرت مبارزة الكروت…", zh: "你输掉了卡牌决斗…", fr: "Vous perdez le duel de cartes…", ru: "Вы проиграли карточную дуэль…" },
    UiString { key: "mg.card_draw", en: "Card duel drawn", ar: "تعادل في مبارزة الكروت", zh: "卡牌决斗平局", fr: "Duel de cartes à égalité", ru: "Карточная дуэль вничью" },
    UiString { key: "mg.card_title_live", en: "Card Duel — Your points {0} · Enemy {1}{2}", ar: "مبارزة الكروت — نقاطك {0} · الخصم {1}{2}", zh: "卡牌决斗 — 你的分数 {0} · 对手 {1}{2}", fr: "Duel de cartes — Vos points {0} · Ennemi {1}{2}", ru: "Карточная дуэль — Ваши очки {0} · Противник {1}{2}" },
    UiString { key: "mg.card_pick_hint", en: " · Pick a card, then a cell", ar: " · اختر كارت وبعدين خانة", zh: " · 选择一张卡，然后选择格子", fr: " · Choisissez une carte, puis une case", ru: " · Выберите карту, затем ячейку" },
    UiString { key: "mg.hidden_card", en: "Hidden Card", ar: "كارت مخفي", zh: "隐藏卡牌", fr: "Carte cachée", ru: "Скрытая карта" },
    UiString { key: "mg.you_label", en: "You: {0}", ar: "أنت: {0}", zh: "你：{0}", fr: "Vous : {0}", ru: "Вы: {0}" },
    UiString { key: "mg.enemy_label", en: "Enemy: {0}", ar: "الخصم: {0}", zh: "对手：{0}", fr: "Ennemi : {0}", ru: "Противник: {0}" },
    UiString { key: "mg.gallery_title_live", en: "Card Gallery — Unlocked {0}/{1} · Card level {2}", ar: "معرض الكروت — مفتوح {0}/{1} · مستوى الكروت {2}", zh: "卡牌画廊 — 已解锁 {0}/{1} · 卡牌等级 {2}", fr: "Galerie de cartes — Débloquées {0}/{1} · Niveau des cartes {2}", ru: "Галерея карт — Открыто {0}/{1} · Уровень карт {2}" },
    UiString { key: "mg.deck_title_live", en: "Deck Builder — Page {0}/{1} · Your cards {2} · Deck power {3}{4}", ar: "منشئ المجموعة — صفحة {0}/{1} · كروتك {2} · قوة المجموعة {3}{4}", zh: "卡组构建 — 第 {0}/{1} 页 · 你的卡 {2} · 卡组强度 {3}{4}", fr: "Créateur de deck — Page {0}/{1} · Vos cartes {2} · Puissance du deck {3}{4}", ru: "Конструктор колоды — Страница {0}/{1} · Ваших карт {2} · Сила колоды {3}{4}" },
    UiString { key: "mg.slot_label", en: "Slot {0}: {1}", ar: "خانة {0}: {1}", zh: "槽位 {0}：{1}", fr: "Emplacement {0} : {1}", ru: "Слот {0}: {1}" },
    UiString { key: "mg.loot_title_live", en: "Card Pack — Packs you have {0}{1}", ar: "حزمة الكروت — حزم معاك {0}{1}", zh: "卡包 — 你拥有的卡包 {0}{1}", fr: "Paquet de cartes — Vos paquets {0}{1}", ru: "Набор карт — У вас наборов {0}{1}" },
    UiString { key: "mg.mirror_title_live", en: "Mirror of Erised — Scenes unlocked {0}/{1} · Played {2}", ar: "مرآة إريسيد — مشاهد مفتوحة {0}/{1} · اتلعبت {2}", zh: "厄里斯魔镜 — 已解锁场景 {0}/{1} · 已播放 {2}", fr: "Miroir du Riséd — Scènes débloquées {0}/{1} · Jouées {2}", ru: "Зеркало Еиналеж — Открыто сцен {0}/{1} · Сыграно {2}" },
    UiString { key: "mg.mirror_category", en: "Category: {0}", ar: "تصنيف: {0}", zh: "类别：{0}", fr: "Catégorie : {0}", ru: "Категория: {0}" },
    UiString { key: "mg.mirror_unknown_scene", en: "Unknown mirror scene", ar: "مشهد مرآة غير معروف", zh: "未知的镜子场景", fr: "Scène de miroir inconnue", ru: "Неизвестная сцена зеркала" },
    UiString { key: "mg.mirror_still_locked", en: "“{0}” is still locked", ar: "«{0}» لسه مقفول", zh: "“{0}”仍未解锁", fr: "« {0} » est encore verrouillée", ru: "«{0}» ещё закрыта" },
    UiString { key: "mg.mirror_pick_first", en: "Pick a scene first", ar: "اختر مشهد الأول", zh: "先选择一个场景", fr: "Choisissez d'abord une scène", ru: "Сначала выберите сцену" },
    UiString { key: "mg.mirror_unknown_move", en: "Unknown mirror move", ar: "حركة مرآة غير معروفة", zh: "未知的镜子操作", fr: "Coup de miroir inconnu", ru: "Неизвестный ход зеркала" },
    UiString { key: "mg.card_new", en: "New card: {0}", ar: "كارت جديد: {0}", zh: "新卡牌：{0}", fr: "Nouvelle carte : {0}", ru: "Новая карта: {0}" },
    UiString { key: "mg.card_extra_copy", en: "Extra copy: {0}", ar: "نسخة إضافية: {0}", zh: "额外副本：{0}", fr: "Copie supplémentaire : {0}", ru: "Дополнительная копия: {0}" },
    UiString { key: "mg.cards_evolved", en: "Cards evolved to level {0}!", ar: "الكروت اتطورت للمستوى {0}!", zh: "卡牌进化到 {0} 级！", fr: "Cartes évoluées au niveau {0} !", ru: "Карты улучшены до уровня {0}!" },
    UiString { key: "room.map", en: "Map", ar: "الخريطة", zh: "地图", fr: "Carte", ru: "Карта" },
    UiString { key: "room.main_room", en: "Main Room", ar: "الغرفة الرئيسية", zh: "主房间", fr: "Pièce principale", ru: "Главная комната" },
    UiString { key: "room.my_office_tip", en: "My office", ar: "مكتبي", zh: "我的办公室", fr: "Mon bureau", ru: "Мой кабинет" },
    UiString { key: "room.weasley_store", en: "Weasley Store", ar: "متجر ويزلي", zh: "韦斯莱商店", fr: "Boutique Weasley", ru: "Магазин Уизли" },
    UiString { key: "room.clothing_store", en: "Clothing Store", ar: "متجر الملابس", zh: "服装店", fr: "Boutique de vêtements", ru: "Магазин одежды" },
    UiString { key: "room.mafkin_tip", en: "Mafkin's store", ar: "متجر مافكين", zh: "马夫金的商店", fr: "Boutique de Mafkin", ru: "Магазин Мафкин" },
    UiString { key: "room.snape_office", en: "Snape's Office", ar: "مكتب سناب", zh: "斯内普的办公室", fr: "Bureau de Rogue", ru: "Кабинет Снейпа" },
    UiString { key: "room.seventh_floor", en: "Seventh Floor", ar: "الدور السابع", zh: "七楼", fr: "Septième étage", ru: "Седьмой этаж" },
    UiString { key: "room.lake", en: "The Lake", ar: "البحيرة", zh: "湖", fr: "Le lac", ru: "Озеро" },
    UiString { key: "room.forest", en: "The Forest", ar: "الغابة", zh: "森林", fr: "La forêt", ru: "Лес" },
    UiString { key: "room.attic", en: "The Attic", ar: "العلّية", zh: "阁楼", fr: "Le grenier", ru: "Чердак" },
    UiString { key: "room.poster", en: "Poster", ar: "الملصق", zh: "海报", fr: "Affiche", ru: "Плакат" },
    UiString { key: "room.examine_fireplace", en: "Examine the Fireplace", ar: "افحص المدفأة", zh: "查看壁炉", fr: "Examiner la cheminée", ru: "Осмотреть камин" },
    UiString { key: "room.fireplace", en: "Fireplace", ar: "المدفأة", zh: "壁炉", fr: "Cheminée", ru: "Камин" },
    UiString { key: "room.fireplace_tip", en: "Light / put out", ar: "أشعل / أطفئ", zh: "点燃 / 熄灭", fr: "Allumer / éteindre", ru: "Зажечь / погасить" },
    UiString { key: "room.examine_cupboard", en: "Examine the Cupboard", ar: "افحص الخزانة", zh: "查看柜子", fr: "Examiner l'armoire", ru: "Осмотреть шкаф" },
    UiString { key: "room.search_cupboard", en: "Search the Cupboard", ar: "فتّش الخزانة", zh: "搜查柜子", fr: "Fouiller l'armoire", ru: "Обыскать шкаф" },
    UiString { key: "room.examine_phoenix", en: "Examine the Phoenix", ar: "افحص العنقاء", zh: "查看凤凰", fr: "Examiner le phénix", ru: "Осмотреть феникса" },
    UiString { key: "room.feed_phoenix", en: "Feed the Phoenix", ar: "أطعم العنقاء", zh: "喂凤凰", fr: "Nourrir le phénix", ru: "Покормить феникса" },
    UiString { key: "room.pet_phoenix", en: "Pet the Phoenix", ar: "دلّع العنقاء", zh: "抚摸凤凰", fr: "Caresser le phénix", ru: "Погладить феникса" },
    UiString { key: "room.examine_door", en: "Examine the Door", ar: "افحص الباب", zh: "查看门", fr: "Examiner la porte", ru: "Осмотреть дверь" },
    UiString { key: "room.door_map", en: "Door — Map", ar: "الباب — الخريطة", zh: "门 — 地图", fr: "Porte — Carte", ru: "Дверь — Карта" },
    UiString { key: "room.open_door", en: "Open the Door", ar: "افتح الباب", zh: "打开门", fr: "Ouvrir la porte", ru: "Открыть дверь" },
    UiString { key: "room.examine_desk", en: "Examine the Desk", ar: "افحص المكتب", zh: "查看书桌", fr: "Examiner le bureau", ru: "Осмотреть стол" },
    UiString { key: "room.sleep", en: "Sleep", ar: "نام", zh: "睡觉", fr: "Dormir", ru: "Спать" },
    UiString { key: "room.sleep_tip", en: "Night falls", ar: "ييجي الليل", zh: "夜幕降临", fr: "La nuit tombe", ru: "Наступает ночь" },
    UiString { key: "room.wake", en: "Wake Up", ar: "اصحى", zh: "醒来", fr: "Se réveiller", ru: "Проснуться" },
    UiString { key: "room.wake_tip", en: "Day breaks", ar: "ييجي النهار", zh: "天亮了", fr: "Le jour se lève", ru: "Наступает день" },
    UiString { key: "room.candle", en: "Candle", ar: "شمعة", zh: "蜡烛", fr: "Bougie", ru: "Свеча" },
    UiString { key: "room.summon_tip", en: "Summon {0}", ar: "استدعِ {0}", zh: "召唤 {0}", fr: "Invoquer {0}", ru: "Призвать: {0}" },
    UiString { key: "room.mail", en: "Mail", ar: "البريد", zh: "邮件", fr: "Courrier", ru: "Почта" },
    UiString { key: "room.bag", en: "Bag", ar: "الحقيبة", zh: "背包", fr: "Sac", ru: "Сумка" },
    UiString { key: "room.paperwork", en: "Do Paperwork", ar: "اشتغل ورق", zh: "处理文书", fr: "Faire la paperasse", ru: "Заняться бумагами" },
    UiString { key: "room.cards", en: "Cards", ar: "الكروت", zh: "卡牌", fr: "Cartes", ru: "Карты" },
    UiString { key: "room.cheats", en: "Cheats Menu", ar: "قائمة الغش", zh: "作弊菜单", fr: "Menu de triche", ru: "Меню читов" },
    UiString { key: "room.brewing_station", en: "Brewing Station", ar: "محطة التحضير", zh: "酿造站", fr: "Station de brassage", ru: "Станция зельеварения" },
    UiString { key: "room.shelves", en: "Shelves", ar: "الرفوف", zh: "架子", fr: "Étagères", ru: "Полки" },
    UiString { key: "room.picture", en: "Picture", ar: "الصورة", zh: "画像", fr: "Tableau", ru: "Картина" },
    UiString { key: "room.snake_statue", en: "Snake Statue", ar: "التمثال", zh: "蛇雕像", fr: "Statue de serpent", ru: "Статуя змеи" },
    UiString { key: "room.snape_at_desk", en: "Snape's Desk", ar: "مكتب سناب", zh: "斯内普的书桌", fr: "Bureau de Rogue", ru: "Стол Снейпа" },
    UiString { key: "room.candelabra", en: "Candelabra", ar: "الشمعدان", zh: "烛台", fr: "Candélabre", ru: "Канделябр" },
    UiString { key: "room.door_back", en: "Door — Back", ar: "الباب — ارجع", zh: "门 — 返回", fr: "Porte — Retour", ru: "Дверь — Назад" },
    UiString { key: "room.door_enter", en: "Door — Enter", ar: "الباب — ادخل", zh: "门 — 进入", fr: "Porte — Entrer", ru: "Дверь — Войти" },
    UiString { key: "room.mirror", en: "Mirror", ar: "المرآة", zh: "镜子", fr: "Miroir", ru: "Зеркало" },
    UiString { key: "room.enter_store", en: "Enter the Store", ar: "ادخل المتجر", zh: "进入商店", fr: "Entrer dans la boutique", ru: "Войти в магазин" },
    UiString { key: "room.title", en: "Room", ar: "الغرفة", zh: "房间", fr: "Pièce", ru: "Комната" },
    UiString { key: "frame.error", en: "Something went wrong ({0}) — tap to return to the main room.", ar: "حصلت مشكلة ({0}) — اضغط للرجوع للغرفة الرئيسية.", zh: "出了点问题（{0}）— 点击返回主房间。", fr: "Un problème est survenu ({0}) — touchez pour revenir à la pièce principale.", ru: "Что-то пошло не так ({0}) — нажмите, чтобы вернуться в главную комнату." },
    UiString { key: "frame.end", en: "The end — tap to start again.", ar: "انتهت اللعبة — اضغط للبدء من جديد.", zh: "游戏结束 — 点击重新开始。", fr: "Fin — touchez pour recommencer.", ru: "Конец — нажмите, чтобы начать заново." },
    UiString { key: "frame.progress", en: "Day {0} {1} • {2}/{3}", ar: "يوم {0} {1} • {2}/{3}", zh: "第 {0} 天 {1} • {2}/{3}", fr: "Jour {0} {1} • {2}/{3}", ru: "День {0} {1} • {2}/{3}" },
    UiString { key: "setting.tutorials", en: "Tutorials", ar: "الشروحات", zh: "游戏教程", fr: "Tutoriels", ru: "Обучение" },
    UiString { key: "setting.tooltips", en: "Tooltips", ar: "التلميحات", zh: "工具提示", fr: "Infobulles", ru: "Подсказки" },
    UiString { key: "setting.system_cursor", en: "System Cursor", ar: "مؤشر النظام", zh: "系统光标", fr: "Curseur système", ru: "Системный курсор" },
    UiString { key: "setting.autosaves", en: "Autosaves", ar: "الحفظ التلقائي", zh: "自动存档", fr: "Sauvegardes automatiques", ru: "Автосохранения" },
    UiString { key: "setting.updates", en: "Automatic Update Check", ar: "التحقق التلقائي من التحديثات", zh: "自动检查更新", fr: "Vérification automatique des mises à jour", ru: "Автопроверка обновлений" },
    UiString { key: "setting.skip_unseen", en: "Skip Unseen Text", ar: "تخطي النص غير المقروء", zh: "跳过未读文本", fr: "Passer le texte non lu", ru: "Пропускать непрочитанный текст" },
    UiString { key: "setting.skip_after_choices", en: "Skip to Next Choice", ar: "تخطي حتى قائمة الحوار", zh: "跳到下一个选项", fr: "Passer jusqu'au prochain choix", ru: "Пропускать до следующего выбора" },
    UiString { key: "setting.fullscreen", en: "Fullscreen", ar: "ملء الشاشة", zh: "全屏幕", fr: "Plein écran", ru: "Полный экран" },
    UiString { key: "setting.tearing", en: "Tearing", ar: "التمزق", zh: "画面撕裂", fr: "Déchirement", ru: "Разрывы кадра" },
    UiString { key: "setting.compact_interface", en: "Compact Interfaces", ar: "واجهات مدمجة", zh: "紧凑界面", fr: "Interfaces compactes", ru: "Компактные интерфейсы" },
    UiString { key: "setting.parallax", en: "Parallax", ar: "المنظور", zh: "视差", fr: "Parallaxe", ru: "Параллакс" },
    UiString { key: "setting.kinetic_text", en: "Kinetic Text", ar: "نص متحرك", zh: "动态文字", fr: "Texte cinétique", ru: "Кинетический текст" },
    UiString { key: "setting.lifelike", en: "2.5D Animation", ar: "رسوم متحركة 2.5D", zh: "2.5D 动画", fr: "Animation 2.5D", ru: "Анимация 2.5D" },
    UiString { key: "setting.animations", en: "Animations", ar: "الحركات", zh: "动画", fr: "Animations", ru: "Анимации" },
    UiString { key: "setting.mute_all", en: "Mute All", ar: "كتم الكل", zh: "全部静音", fr: "Tout couper", ru: "Выключить весь звук" },
    UiString { key: "setting.mute_when_minimized", en: "Mute When Minimized", ar: "كتم عند التصغير", zh: "最小化时静音", fr: "Couper le son si réduit", ru: "Без звука при сворачивании" },
    UiString { key: "setting.power_saving", en: "Power Saving", ar: "توفير الطاقة", zh: "省电", fr: "Économie d'énergie", ru: "Энергосбережение" },
    UiString { key: "setting.multithreading", en: "Multithreading", ar: "تعدد المسارات", zh: "多线程", fr: "Multithread", ru: "Многопоточность" },
    UiString { key: "setting.cache_surfaces", en: "Cache Surfaces", ar: "تخزين الأسطح مؤقتًا", zh: "缓存表面", fr: "Mettre les surfaces en cache", ru: "Кэшировать поверхности" },
    UiString { key: "setting.lower_resolution", en: "Lower Internal Resolution", ar: "تقليل الدقة الداخلية", zh: "降低内部分辨率", fr: "Baisser la résolution interne", ru: "Снизить внутреннее разрешение" },
    UiString { key: "setting.lower_text_resolution", en: "Lower Text Resolution", ar: "تقليل دقة النص", zh: "降低文字分辨率", fr: "Baisser la résolution du texte", ru: "Снизить разрешение текста" },
    UiString { key: "setting.text_to_speech", en: "Text to Speech", ar: "تحويل النص لكلام", zh: "文字转语音", fr: "Synthèse vocale", ru: "Озвучивание текста" },
    UiString { key: "setting.text_cps", en: "Text Speed", ar: "سرعة النص", zh: "文字速度", fr: "Vitesse du texte", ru: "Скорость текста" },
    UiString { key: "setting.afm_time", en: "Auto-Forward Time", ar: "وقت التقديم التلقائي", zh: "自动前进时间", fr: "Temps d'avance automatique", ru: "Время автопрокрутки" },
    UiString { key: "setting.music_volume", en: "Music Volume", ar: "صوت الموسيقى", zh: "背景音乐", fr: "Volume de la musique", ru: "Громкость музыки" },
    UiString { key: "setting.sound_volume", en: "Sound Volume", ar: "صوت المؤثرات", zh: "音效音量", fr: "Volume des effets", ru: "Громкость эффектов" },
    UiString { key: "setting.weather_volume", en: "Weather Volume", ar: "صوت الطقس", zh: "天气音量", fr: "Volume de la météo", ru: "Громкость погоды" },
    UiString { key: "setting.image_cache_mb", en: "Image Cache", ar: "ذاكرة الصور المؤقتة", zh: "图片缓存", fr: "Cache d'images", ru: "Кэш изображений" },
    UiString { key: "tutorial.moodngifts.title", en: "Mood & Gifts", ar: "المزاج والهدايا", zh: "心情与礼物", fr: "Humeur et cadeaux", ru: "Настроение и подарки" },
    UiString { key: "tutorial.moodngifts.body", en: "Sometimes your choices may upset some characters, just like in life. You can try and avoid picking options that you think would upset them, but if you mess up, buy them some nice {color=#204997}{b}gift{/b}{/color} and they might forgive you. Keep in mind that every character has their own gift preferences.\n\nAlternatively, you can wait until they calm down but who knows how long that would take.", ar: "أحيانًا قد تغضب بعض الشخصيات من اختياراتك، تمامًا مثل الحياة. يمكنك محاولة تجنب اختيار خيارات تعتقد أنها ستغضبهم، لكن إذا أخطأت، اشترِ لهم بعض {color=#204997}{b}الهدايا{/b}{/color} اللطيفة وقد يغفرون لك. تذكر أن كل شخصية لها تفضيلات مختلفة للهدايا.\n\nأو يمكنك الانتظار حتى يهدأوا لكن من يعرف كم سيستغرق ذلك.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.hangouts.title", en: "Hangouts", ar: "الخروج معًا", zh: "聚会与陪伴", fr: "Sorties et compagnie", ru: "Встречи и компания" },
    UiString { key: "tutorial.hangouts.body", en: "Getting to know your accomplices is an important aspect of progressing through the game. Hanging out with Snape for example improves your friendship and support which has various benefits such as story and character related unlockables.", ar: "التعرف على شركائك هو جانب مهم في التقدم في اللعبة. الخروج مع سناب على سبيل المثال يحسن صداقتك ودعمك مما له فوائد متنوعة مثل عناصر القصة والشخصيات.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.workngold.title", en: "Working & Gold", ar: "العمل والذهب", zh: "工作与金币", fr: "Travail et or", ru: "Работа и золото" },
    UiString { key: "tutorial.workngold.body", en: "Gold is a universal currency in the magical world. To earn gold you must complete at least one full report for the ministry. You can start working by clicking on the desk and then the quill and parchment icon.\n\nYou might find other work opportunities as you progress through the game. Please note that characters may not be available at all times.", ar: "الذهب هو عملة عالمية في العالم السحري. لكسب الذهب يجب أن تكمل تقريرًا كاملًا واحدًا على الأقل للوزارة. يمكنك البدء في العمل بالنقر على المكتب ثم أيقونة القلم والورق.\n\nقد تجد فرص عمل أخرى أثناء تقدمك في اللعبة. يرجى ملاحظة أن الشخصيات قد لا تكون متاحة في كل الأوقات.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.inventory.title", en: "Inventory & Items", ar: "المخزون والعناصر", zh: "库存与物品", fr: "Inventaire et objets", ru: "Инвентарь и предметы" },
    UiString { key: "tutorial.inventory.body", en: "To view your items, open the inventory screen by interacting with the backpack icon in the top right corner.\n\nThe inventory is split into two main categories:\n\n{color=#204997}{b}Gifts{/b}{/color} - Items that can be given to other characters.\n{color=#204997}{b}Quest Items{/b}{/color} - Important items related to game progression. Some items can be used by clicking on the {b}USE{/b} button when the item is selected.", ar: "عشان تشوف حاجاتك، افتح شاشة الحقيبة بالضغط على أيقونة الشنطة في الركن اليمين فوق.\n\nالحقيبة مقسومة لفئتين رئيسيتين:\n\n{color=#204997}{b}هدايا{/b}{/color} - حاجات تقدر تديها لشخصيات تانية.\n{color=#204997}{b}حاجات المهام{/b}{/color} - حاجات مهمة متعلقة بتقدم اللعبة. بعض الحاجات تقدر تستخدمها بالضغط على زرار {b}استخدم{/b} لما تكون مختارة.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.schedule.title", en: "Wardrobe & Scheduling", ar: "الدولاب والجدولة", zh: "服装与日程", fr: "Vêtements et planification", ru: "Одежда и расписание" },
    UiString { key: "tutorial.schedule.body", en: "You can colourize, strip, and assign clothing to a character in the Wardrobe menu.\n{color=#204997}{b}Left-clicking{/b}{/color} an item or outfit equips it, as long as the character is willing. {color=#204997}{b}Right-clicking{/b}{/color} an item or outfit offers additional management and shortcut options.\n\nOne such option is outfit scheduling, which lets you decide which outfits a character should wear based on the weather and time of day. This feature can be toggled inside the wardrobe settings.", ar: "تقدر تلون وتشيل وتحط هدوم لشخصية في قايمة الدولاب.\n{color=#204997}{b}الضغط الشمال{/b}{/color} على حاجة أو طقم بيلبسها، لو الشخصية موافقة. {color=#204997}{b}الضغط اليمين{/b}{/color} على حاجة أو طقم بيديك خيارات إدارة وشورت كت زيادة.\n\nواحد من الخيارات دي هو جدولة الملابس، اللي بيخليك تقرر الشخصية تلبس إيه حسب الجو والوقت. الخاصية دي تقدر تفعلها من إعدادات الدولاب.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.points.title", en: "House Points", ar: "نقاط البيوت", zh: "学院积分", fr: "Points de Maison", ru: "Очки факультетов" },
    UiString { key: "tutorial.points.body", en: "House points are awarded to students for excelling in their assignments. You can manipulate the points system directly by awarding points to students for completing their tasks, or by befriending the teachers.\n\nCertain characters are more invested in house points. Keep an eye on the lowest banner to track the leader.", ar: "نقاط البيوت بتتدي للطلبة لما يتفوقوا في واجباتهم. تقدر تتحكم في نظام النقاط مباشرة بأنك تدي نقاط للطلبة لما يخلصوا مهامهم، أو بأنك تصاحب المدرسين.\n\nفي شخصيات مهتمة بنقاط البيوت أكتر. خلي عينك على البانر اللي تحت عشان تتابع المتصدر.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.map.title", en: "Navigation", ar: "التنقل", zh: "旅行与地图", fr: "Voyage et carte", ru: "Путешествия и карта" },
    UiString { key: "tutorial.map.body", en: "The map allows you to traverse the castle by clicking on one of the icons. Highlighted areas indicate a new event on that location. You can access the map by interacting with the hand icon inside the door menu.", ar: "الخريطة بتسمحلك تتنقل في القلعة بالضغط على واحدة من الأيقونات. المناطق المضيئة بتدل على حدث جديد في المكان ده. تقدر توصل للخريطة بالتفاعل مع أيقونة الإيد جوه قائمة الباب.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.time.title", en: "Passing Time", ar: "تمضية الوقت", zh: "跳过时间", fr: "Passer le temps", ru: "Пропуск времени" },
    UiString { key: "tutorial.time.body", en: "There are many activities you may do at Hogwarts, but occasionally there might not be much to do.\nIf this is the case then you can pass time by clicking on the {color=#204997}{b}Sleep{/b}{/color} located in the desk menu.\n\n{size=-2}Or you could always rub one out for old time's sake. The choice is yours.{/size}", ar: "في أنشطة كتير تقدر تعملها في هوجوورتس، بس أحيانًا ممكن ميكونش فيه حاجة كتير تعملها.\nلو ده حصل، تقدر تمضي الوقت بالضغط على {color=#204997}{b}نوم{/b}{/color} اللي في قائمة المكتب.\n\n{size=-2}أو تقدر دايمًا تضرب لنفسك واحدة عشان الذكريات القديمة. الاختيار اختيارك.{/size}", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.mail.title", en: "Mail", ar: "البريد", zh: "邮件", fr: "Courrier", ru: "Почта" },
    UiString { key: "tutorial.mail.body", en: "Owls will occasionally bring you letters or parcels. Click on the owl or parcel to interact with it.\n\nUnlike mail pigeons, owls are tidy creatures and won't shit all over your floors. Theoretically...", ar: "البوم هيجيبلك جوابات أو طرود من وقت للتاني. اضغط على البومة أو الطرد عشان تتفاعل معاه.\n\nعكس حمام البريد، البوم كائنات نضيفة ومش هتخرا على أرضياتك كلها. نظريًا...", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.brewing.title", en: "Potions Brewing", ar: "تحضير الجرعات", zh: "酿造药水", fr: "Brasser des potions", ru: "Варка зелий" },
    UiString { key: "tutorial.brewing.body", en: "Brewing potions wasn't always an easy task, but thanks to Magic Cauldron incorporated (TM), the entire process became automated. Once you have the required ingredients in your inventory, simply click on the {color=#204997}{b}cauldron{/b}{/color} to make the desired potion.", ar: "تحضير الجرعات مكانش دايمًا مهمة سهلة، بس بفضل ماجيك كولدرون إنكوربوريتد (TM)، العملية كلها بقت أوتوماتيك. أول ما يكون عندك المكونات المطلوبة في الحقيبة، اضغط ببساطة على {color=#204997}{b}القدر{/b}{/color} عشان تعمل الجرعة اللي عايزها.", zh: "", fr: "", ru: "" },
    UiString { key: "tutorial.milestones.title", en: "Relationship milestones", ar: "محطات العلاقة", zh: "关系里程碑", fr: "Étapes de relation", ru: "Этапы отношений" },
    UiString { key: "tutorial.milestones.body", en: "Hitting a milestone allows you to {color=#204997}{b}level up{/b}{/color} your bond with your virtual companion. Choosing this option advances their story, unlocking more favours and events.\n\nHowever, once you commit, old favours are replaced with new ones. Consider waiting until you've seen all the content on the current level. Choose wisely!", ar: "لما توصل لمحطة، تقدر {color=#204997}{b}ترفع مستوى{/b}{/color} رابطتك مع رفيقك الافتراضي. اختيار الخيار ده بيقدم قصتهم، ويفتح مزايا وأحداث أكتر.\n\nبس أول ما تلتزم، المزايا القديمة بتتبدل بجديدة. فكر تستنى لحد ما تشوف كل المحتوى في المستوى الحالي. اختار بحكمة!", zh: "", fr: "", ru: "" },
    UiString { key: "control.0.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.0.action", en: "Interact", ar: "التفاعل", zh: "传唤", fr: "Interagir", ru: "Взаимодействовать" },
    UiString { key: "control.0.keys", en: "Space or Enter or Left Mouse Button", ar: "مسافة أو Enter أو زر الفأرة الأيسر", zh: "空格或 Enter 或鼠标左键", fr: "Espace ou Entrée ou clic gauche", ru: "Пробел или Enter или левая кнопка мыши" },
    UiString { key: "control.1.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.1.action", en: "Navigate", ar: "التنقل", zh: "浏览", fr: "Naviguer", ru: "Навигация" },
    UiString { key: "control.1.keys", en: "Arrow Keys or Mouse", ar: "الأسهم أو الفأرة", zh: "方向键或鼠标", fr: "Flèches ou souris", ru: "Стрелки или мышь" },
    UiString { key: "control.2.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.2.action", en: "Cancel or Menu", ar: "إلغاء أو القائمة", zh: "取消或菜单", fr: "Annuler ou menu", ru: "Отмена или меню" },
    UiString { key: "control.2.keys", en: "Escape or Right Mouse Button", ar: "Escape أو زر الفأرة الأيمن", zh: "Esc 或 鼠标右键", fr: "Espace ou Clic Droit", ru: "Escape или ПКМ" },
    UiString { key: "control.3.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.3.action", en: "Skip Dialogue", ar: "تخطي الحوار", zh: "跳过对话", fr: "Passer les dialogues", ru: "Пропустить диалог" },
    UiString { key: "control.3.keys", en: "Ctrl or Tab", ar: "Ctrl أو Tab", zh: "控制台", fr: "Ctrl ou Tab", ru: "Ctrl или Tab" },
    UiString { key: "control.4.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.4.action", en: "Roll Back Dialogue", ar: "الرجوع بالحوار", zh: "回退对话", fr: "Dialogue précédent", ru: "Диалог назад" },
    UiString { key: "control.4.keys", en: "Page Up or Mouse Wheel Up", ar: "Page Up أو عجلة الفأرة لأعلى", zh: "Page Up 或鼠标滚轮上", fr: "Page haut ou molette vers le haut", ru: "Page Up или колесо мыши вверх" },
    UiString { key: "control.5.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.5.action", en: "Roll Forward Dialogue", ar: "التقدم بالحوار", zh: "前进对话", fr: "Dialogue suivant", ru: "Диалог вперёд" },
    UiString { key: "control.5.keys", en: "Page Down or Mouse Wheel Down", ar: "Page Down أو عجلة الفأرة لأسفل", zh: "Page Down 或鼠标滚轮下", fr: "Page bas ou molette vers le bas", ru: "Page Down или колесо мыши вниз" },
    UiString { key: "control.6.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.6.action", en: "Hide Interface", ar: "إخفاء الواجهة", zh: "隐藏界面", fr: "Cacher l'interface", ru: "Скрыть интерфейс" },
    UiString { key: "control.6.keys", en: "H or Middle Mouse Button", ar: "H أو ضغط عجلة الفأرة", zh: "H 或鼠标中键", fr: "H ou clic molette", ru: "H или средняя кнопка мыши" },
    UiString { key: "control.7.section", en: "General", ar: "عام", zh: "常规", fr: "Général", ru: "Общее" },
    UiString { key: "control.7.action", en: "Screenshot", ar: "لقطة شاشة", zh: "截屏", fr: "Capture d'écran", ru: "Скриншот" },
    UiString { key: "control.7.keys", en: "Print Screen", ar: "Print Screen", zh: "", fr: "impr écran", ru: "" },
    UiString { key: "control.8.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.8.action", en: "Skip Time", ar: "تخطي الوقت", zh: "跳过", fr: "Saut dans le temps", ru: "Пропустить время" },
    UiString { key: "control.8.keys", en: "S", ar: "S", zh: "", fr: "", ru: "" },
    UiString { key: "control.9.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.9.action", en: "Map", ar: "الخريطة", zh: "地图", fr: "Carte", ru: "Карта" },
    UiString { key: "control.9.keys", en: "M", ar: "M", zh: "", fr: "", ru: "" },
    UiString { key: "control.10.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.10.action", en: "Achievements", ar: "الإنجازات", zh: "成就", fr: "Succès", ru: "Достижения" },
    UiString { key: "control.10.keys", en: "O", ar: "O", zh: "", fr: "", ru: "" },
    UiString { key: "control.11.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.11.action", en: "Inventory", ar: "المخزون", zh: "库存", fr: "Inventaire", ru: "Инвентарь" },
    UiString { key: "control.11.keys", en: "I", ar: "I", zh: "", fr: "", ru: "" },
    UiString { key: "control.12.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.12.action", en: "Pay Respects", ar: "إظهار الاحترام", zh: "致敬", fr: "Rendre hommage", ru: "Засвидетельствовать почтение" },
    UiString { key: "control.12.keys", en: "F", ar: "F", zh: "", fr: "", ru: "" },
    UiString { key: "control.13.section", en: "Gameplay", ar: "أسلوب اللعب", zh: "游戏玩法", fr: "Partie", ru: "Игровой процесс" },
    UiString { key: "control.13.action", en: "Highlight Interactive Objects", ar: "إبراز الأغراض التفاعلية", zh: "高亮显示交互对象", fr: "Mettre en surbrillance les objets utilisables", ru: "Подсветить интерактивные объекты" },
    UiString { key: "control.13.keys", en: "Space", ar: "مسافة", zh: "空间", fr: "Espace", ru: "Пробел" },
    UiString { key: "journal.genie.name", en: "Genie", ar: "الجني", zh: "精灵", fr: "Génie", ru: "Джинн" },
    UiString { key: "journal.genie.house", en: "Magic Lamp", ar: "المصباح السحري", zh: "神灯", fr: "Lampe magique", ru: "Волшебная лампа" },
    UiString { key: "journal.genie.likes", en: "Pranks and tricks", ar: "المقالب والحيل", zh: "恶作剧和把戏", fr: "Farces et tours", ru: "Шутки и трюки" },
    UiString { key: "journal.genie.hates", en: "Confined Spaces", ar: "الأماكن الضيقة", zh: "狭窄空间", fr: "Espaces confinés", ru: "Тесные пространства" },
    UiString { key: "journal.hermione.name", en: "Hermione Granger", ar: "هيرميون جرانجر", zh: "赫敏 格兰杰", fr: "Hermione Granger", ru: "Гермиона Грейнджер" },
    UiString { key: "journal.hermione.house", en: "Gryffindor", ar: "جريفندور", zh: "", fr: "Gryffondor", ru: "" },
    UiString { key: "journal.hermione.likes", en: "Books", ar: "الكتب", zh: "书", fr: "Livres", ru: "Книги" },
    UiString { key: "journal.hermione.hates", en: "Slytherin", ar: "سليذرين", zh: "斯莱特林", fr: "Serpentard", ru: "Слизерин" },
    UiString { key: "journal.cho.name", en: "Cho Chang", ar: "تشو تشانج", zh: "张秋", fr: "Cho Chang", ru: "Чжоу Чанг" },
    UiString { key: "journal.cho.house", en: "Ravenclaw", ar: "رافنكلو", zh: "", fr: "Serdaigle", ru: "" },
    UiString { key: "journal.cho.likes", en: "Winning", ar: "الفوز", zh: "获胜", fr: "Gagner", ru: "Побеждать" },
    UiString { key: "journal.cho.hates", en: "Hermione", ar: "هيرميون", zh: "赫敏", fr: "Hermione", ru: "Гермиона" },
    UiString { key: "journal.luna.name", en: "Luna Lovegood", ar: "لونا لوفجود", zh: "卢娜 洛夫古德", fr: "Luna Lovegood", ru: "Полумна Лавгуд" },
    UiString { key: "journal.luna.house", en: "Ravenclaw", ar: "رافنكلو", zh: "拉文克劳", fr: "Serdaigle", ru: "Когтевран" },
    UiString { key: "journal.luna.likes", en: "Magical creatures", ar: "المخلوقات السحرية", zh: "神奇生物", fr: "Créatures magiques", ru: "Волшебные существа" },
    UiString { key: "journal.luna.hates", en: "Narrow-mindedness", ar: "ضيق الأفق", zh: "狭隘", fr: "Esprit étroit", ru: "Узколобость" },
    UiString { key: "journal.astoria.name", en: "Astoria Greengrass", ar: "أستوريا جرينجراس", zh: "阿斯托利亚 格林格拉斯", fr: "Astoria Greengrass", ru: "Астория Гринграсс" },
    UiString { key: "journal.astoria.house", en: "Slytherin", ar: "سليذرين", zh: "斯莱特林", fr: "Serpentard", ru: "Слизерин" },
    UiString { key: "journal.astoria.likes", en: "Breaking rules", ar: "كسر القواعد", zh: "", fr: "Briser les règles", ru: "" },
    UiString { key: "journal.astoria.hates", en: "Rules", ar: "القواعد", zh: "规则", fr: "Les règles", ru: "Правила" },
    UiString { key: "journal.susan.name", en: "Susan Bones", ar: "سوزان بونز", zh: "苏珊 博恩斯", fr: "Susan Bones", ru: "Сьюзен Боунс" },
    UiString { key: "journal.susan.house", en: "Hufflepuff", ar: "هافلباف", zh: "赫奇帕奇", fr: "Poufsouffle", ru: "Пуффендуй" },
    UiString { key: "journal.susan.likes", en: "Staying out of trouble", ar: "تجنب المشاكل", zh: "远离麻烦", fr: "Éviter les ennuis", ru: "Держаться подальше от неприятностей" },
    UiString { key: "journal.susan.hates", en: "Attention", ar: "لفت الانتباه", zh: "引人注目", fr: "L'attention", ru: "Внимание" },
    UiString { key: "journal.tonks.name", en: "Nymphadora Tonks", ar: "نيمفادورا تونكس", zh: "尼法朵拉 唐克斯", fr: "Nymphadora Tonks", ru: "Нимфадора Тонкс" },
    UiString { key: "journal.tonks.house", en: "Hufflepuff", ar: "هافلباف", zh: "", fr: "Poufsouffle", ru: "" },
    UiString { key: "journal.tonks.likes", en: "Company and trouble", ar: "الصحبة والمشاكل", zh: "陪伴和麻烦", fr: "Compagnie et ennuis", ru: "Компания и неприятности" },
    UiString { key: "journal.tonks.hates", en: "Pineapple Pizza", ar: "بيتزا الأناناس", zh: "菠萝披萨", fr: "Pizza à l'ananas", ru: "Пицца с ананасами" },
    UiString { key: "journal.snape.name", en: "Severus Snape", ar: "سيفيروس سناب", zh: "西弗勒斯 斯内普", fr: "Severus Rogue", ru: "Северус Снегг" },
    UiString { key: "journal.snape.house", en: "Slytherin", ar: "سليذرين", zh: "斯莱特林", fr: "Serpentard", ru: "Слизерин" },
    UiString { key: "journal.snape.likes", en: "Silence", ar: "الصمت", zh: "", fr: "Silence", ru: "" },
    UiString { key: "journal.snape.hates", en: "Everyone", ar: "الجميع", zh: "所有人", fr: "Tout le monde", ru: "Все" },
    UiString { key: "meta.mood_word.0", en: "Cheerful", ar: "مبتهج", zh: "愉快", fr: "Joyeux", ru: "Радостный" },
    UiString { key: "meta.mood_word.1", en: "Hesitant", ar: "متردد", zh: "犹豫", fr: "Hésitant", ru: "Нерешительный" },
    UiString { key: "meta.mood_word.2", en: "Gloomy", ar: "كئيب", zh: "忧郁", fr: "Morose", ru: "Мрачный" },
    UiString { key: "meta.mood_word.3", en: "Stern", ar: "صارم", zh: "严厉", fr: "Sévère", ru: "Строгий" },
    UiString { key: "meta.mood_word.4", en: "Slightly Annoyed", ar: "منزعج قليلًا", zh: "有点烦", fr: "Légèrement agacé", ru: "Слегка раздражён" },
    UiString { key: "meta.mood_word.5", en: "Annoyed", ar: "منزعج", zh: "烦躁", fr: "Agacé", ru: "Раздражён" },
    UiString { key: "meta.mood_word.6", en: "Displeased", ar: "مستاء", zh: "不满", fr: "Mécontent", ru: "Недоволен" },
    UiString { key: "meta.mood_word.7", en: "Angry", ar: "غاضب", zh: "生气", fr: "En colère", ru: "Зол" },
    UiString { key: "meta.mood_word.8", en: "Furious", ar: "ثائر", zh: "暴怒", fr: "Furieux", ru: "В ярости" },
    UiString { key: "meta.weekday.0", en: "Monday", ar: "الاثنين", zh: "星期一", fr: "Lundi", ru: "Понедельник" },
    UiString { key: "meta.weekday.1", en: "Tuesday", ar: "الثلاثاء", zh: "星期二", fr: "Mardi", ru: "Вторник" },
    UiString { key: "meta.weekday.2", en: "Wednesday", ar: "الأربعاء", zh: "星期三", fr: "Mercredi", ru: "Среда" },
    UiString { key: "meta.weekday.3", en: "Thursday", ar: "الخميس", zh: "星期四", fr: "Jeudi", ru: "Четверг" },
    UiString { key: "meta.weekday.4", en: "Friday", ar: "الجمعة", zh: "星期五", fr: "Vendredi", ru: "Пятница" },
    UiString { key: "meta.weekday.5", en: "Saturday", ar: "السبت", zh: "星期六", fr: "Samedi", ru: "Суббота" },
    UiString { key: "meta.weekday.6", en: "Sunday", ar: "الأحد", zh: "星期日", fr: "Dimanche", ru: "Воскресенье" },
    UiString { key: "meta.period.0", en: "Janemar", ar: "جانيمار", zh: "", fr: "", ru: "" },
    UiString { key: "meta.period.1", en: "Aprimju", ar: "أبريمجو", zh: "", fr: "", ru: "" },
    UiString { key: "meta.period.2", en: "Juliasep", ar: "جولياسيب", zh: "", fr: "", ru: "" },
    UiString { key: "meta.period.3", en: "Octobrinde", ar: "أوكتوبرايند", zh: "", fr: "", ru: "" },
    UiString { key: "meta.weather.clear", en: "Clear ☀️", ar: "صافٍ ☀️", zh: "晴 ☀️", fr: "Dégagé ☀️", ru: "Ясно ☀️" },
    UiString { key: "meta.weather.cloudy", en: "Partly Cloudy ⛅", ar: "غائم جزئيًا ⛅", zh: "多云 ⛅", fr: "Partiellement nuageux ⛅", ru: "Переменная облачность ⛅" },
    UiString { key: "meta.weather.overcast", en: "Overcast ☁️", ar: "غائم ☁️", zh: "阴 ☁️", fr: "Couvert ☁️", ru: "Пасмурно ☁️" },
    UiString { key: "meta.weather.snow", en: "Snow 🌨️", ar: "ثلج 🌨️", zh: "雪 🌨️", fr: "Neige 🌨️", ru: "Снег 🌨️" },
    UiString { key: "meta.weather.rain", en: "Rain 🌧️", ar: "مطر 🌧️", zh: "雨 🌧️", fr: "Pluie 🌧️", ru: "Дождь 🌧️" },
    UiString { key: "meta.weather.storm", en: "Storm 🌩️", ar: "عاصفة 🌩️", zh: "暴风雨 🌩️", fr: "Orage 🌩️", ru: "Гроза 🌩️" },
    UiString { key: "meta.weather.unknown", en: "Unknown", ar: "غير معروف", zh: "未知", fr: "Inconnu", ru: "Неизвестно" },
    UiString { key: "achievement.tooltip.name", en: "A big surprise", ar: "مفاجأة كبيرة", zh: "", fr: "Une grosse surprise", ru: "Большой сюрприз" },
    UiString { key: "achievement.tooltip.desc", en: "Discovered more than the tip of the tool inside the settings.", ar: "اكتشفت أكثر مما يبدو في الإعدادات", zh: "", fr: "Découvrir plus que la pointe de l'outil dans les paramètres.", ru: "Обнаружил в настройках больше, чем просто кончик инструмента." },
    UiString { key: "achievement.Credits.name", en: "New game, who this?", ar: "بداية جديدة", zh: "", fr: "Nouvelle partie, j'écoute?", ru: "Новая игра, кто это?" },
    UiString { key: "achievement.Credits.desc", en: "Watched the credits.", ar: "شاهدت شارة النهاية", zh: "", fr: "Regarder les crédits.", ru: "Посмотрел титры." },
    UiString { key: "achievement.gold.name", en: "Gold Digger", ar: "منقب الذهب", zh: "", fr: "Chercheur d'or", ru: "Золотоискатель" },
    UiString { key: "achievement.gold.desc", en: "Acquired 10,000 gold coins.", ar: "جمعت 10000 عملة ذهبية", zh: "", fr: "Acquérir 10,000 pièces d'or.", ru: "Получено 10 000 золотых монет." },
    UiString { key: "achievement.drunkard.name", en: "Drunken Master", ar: "سيد النبيذ", zh: "", fr: "Maître ivrogne", ru: "Пьяный мастер" },
    UiString { key: "achievement.drunkard.desc", en: "Acquired 25 bottles of wine.", ar: "جمعت 25 زجاجة نبيذ", zh: "", fr: "Acquérir 25 bouteilles de vin.", ru: "Получено 25 бутылок вина." },
    UiString { key: "achievement.workaholic.name", en: "Workaholic", ar: "مدمن العمل", zh: "", fr: "Bourreau de travail", ru: "Трудоголик" },
    UiString { key: "achievement.workaholic.desc", en: "Completed five full reports.", ar: "أنهيت خمسة تقارير كاملة", zh: "", fr: "Finir cinq rapports complets.", ru: "Завершено пять полных отчетов." },
    UiString { key: "achievement.fireplace.name", en: "Feel the Heat", ar: "اشعر بالحرارة", zh: "", fr: "Sentir la chaleur", ru: "Почувствуй жар" },
    UiString { key: "achievement.fireplace.desc", en: "Lit the fireplace 5 times.", ar: "أشعلت المدفأة 5 مرات", zh: "", fr: "Allumer la cheminée 5 fois.", ru: "Камин зажжен 5 раз." },
    UiString { key: "achievement.peta.name", en: "I think I forgot something...", ar: "أظن أنني نسيت شيئًا", zh: "", fr: "Je crois que j'ai oublié quelque chose...", ru: "Кажется, я что-то забыл..." },
    UiString { key: "achievement.peta.desc", en: "Forgot to feed the bird 50 days in a row.", ar: "نسيت إطعام الطائر 50 يومًا متتاليًا", zh: "", fr: "Oublier de nourrir l'oiseau 50 jours de suite.", ru: "Забывал кормить птицу 50 дней подряд." },
    UiString { key: "achievement.jerkoff.name", en: "Regular Wand Polish", ar: "عادة سرية", zh: "", fr: "Polissage régulier de baguette", ru: "Регулярная полировка палочки" },
    UiString { key: "achievement.jerkoff.desc", en: "Jerked off 10 times.", ar: "كررت عادتك السرية 10 مرات", zh: "", fr: "Se branler 10 fois.", ru: "Подрочил 10 раз." },
    UiString { key: "achievement.petpal.name", en: "Regular stroking", ar: "صديق الطائر", zh: "", fr: "Caresses régulières", ru: "Регулярное поглаживание" },
    UiString { key: "achievement.petpal.desc", en: "Petted the bird 25 times.", ar: "دللت الطائر 25 مرة", zh: "", fr: "Caresser l'oiseau 25 fois.", ru: "Погладил птицу 25 раз." },
    UiString { key: "achievement.postman.name", en: "Poster Boy", ar: "جامع الملصقات", zh: "", fr: "Tête d'affiche", ru: "Мальчик с плаката" },
    UiString { key: "achievement.postman.desc", en: "Bought all posters from the store.", ar: "اشتريت كل الملصقات من المتجر", zh: "", fr: "Acheter tous les affiches dans le magasin.", ru: "Куплены все плакаты из магазина." },
    UiString { key: "achievement.hats.name", en: "Mad Hatter", ar: "صانع القبعات", zh: "", fr: "Gentleman Sapeur", ru: "Безумный Шляпник" },
    UiString { key: "achievement.hats.desc", en: "Bought all hats from the store.", ar: "اشتريت كل القبعات من المتجر", zh: "", fr: "Acheter tous les chapeaux dans le magasin.", ru: "Куплены все шляпы из магазина." },
    UiString { key: "achievement.bros.name", en: "Bros before hoes", ar: "أصدقاء قبل كل شيء", zh: "", fr: "Les potes avant les putes", ru: "Братаны важнее шлюх" },
    UiString { key: "achievement.bros.desc", en: "Became best pals with Snape.", ar: "أصبحت صديقًا مقربًا لسناب", zh: "", fr: "Devenir super pote avec Rogue.", ru: "Стал лучшим другом Снегга." },
    UiString { key: "achievement.decorator.name", en: "Decorator", ar: "المزخرف", zh: "", fr: "Décorateur", ru: "Декоратор" },
    UiString { key: "achievement.decorator.desc", en: "Applied a decoration.", ar: "طبقت زخرفة على الغرفة", zh: "", fr: "Appliquer une décoration.", ru: "Применено украшение." },
    UiString { key: "achievement.firstpotion.name", en: "Brewing 101", ar: "تحضير الجرعات 101", zh: "", fr: "Brassage 101", ru: "Зельеварение 101" },
    UiString { key: "achievement.firstpotion.desc", en: "Brewed your first potion.", ar: "حضرت أول جرعة لك", zh: "", fr: "Brasser votre première potion.", ru: "Сварено первое зелье." },
    UiString { key: "achievement.unlockher.name", en: "Granger Danger", ar: "خطر جرانجر", zh: "", fr: "Danger Granger", ru: "Опасная Грейнджер" },
    UiString { key: "achievement.unlockher.desc", en: "Unlocked Hermione Granger.", ar: "فتحت هيرميون جرانجر", zh: "", fr: "Débloquer Hermione Granger.", ru: "Разблокирована Гермиона Грейнджер." },
    UiString { key: "achievement.unlockcho.name", en: "Chang Dynasty", ar: "سلالة تشانج", zh: "", fr: "Dynastie Chang", ru: "Династия Чанг" },
    UiString { key: "achievement.unlockcho.desc", en: "Unlocked Cho Chang.", ar: "فتحت تشو تشانج", zh: "", fr: "Débloquer Cho Chang.", ru: "Разблокирована Чжоу Чанг." },
    UiString { key: "achievement.unlocklun.name", en: "Looney Tunes", ar: "ألحان مجنونة", zh: "", fr: "", ru: "Чокнутые мелодии" },
    UiString { key: "achievement.unlocklun.desc", en: "Unlocked Luna Lovegood.", ar: "فتحت لونا لوفجود", zh: "", fr: "Débloquer Luna Lovegood.", ru: "Разблокирована Полумна Лавгуд." },
    UiString { key: "achievement.unlockast.name", en: "Green Peas", ar: "حبات خضراء", zh: "", fr: "Petits pois", ru: "Зеленый горошек" },
    UiString { key: "achievement.unlockast.desc", en: "Unlocked Astoria Greengrass.", ar: "فتحت أستوريا جرينجراس", zh: "", fr: "Débloquer Astoria Greengrass.", ru: "Разблокирована Астория Гринграсс." },
    UiString { key: "achievement.unlockton.name", en: "Nymphadoreador", ar: "تونكس المتغيرة", zh: "", fr: "Nymphadoréador", ru: "Нимфадорадор" },
    UiString { key: "achievement.unlockton.desc", en: "Unlocked Nymphadora Tonks.", ar: "فتحت نيمفادورا تونكس", zh: "", fr: "Débloquer Nymphadora Tonks.", ru: "Разблокирована Нимфадора Тонкс." },
    UiString { key: "achievement.unlocksus.name", en: "Boner", ar: "سوزان بونز", zh: "", fr: "", ru: "Стояк" },
    UiString { key: "achievement.unlocksus.desc", en: "Unlocked Susan Bones.", ar: "فتحت سوزان بونز", zh: "", fr: "Débloquer Susan Bones.", ru: "Разблокирована Сьюзен Боунс." },
    UiString { key: "achievement.unlocksna.name", en: "Strictly colleagues", ar: "زملاء بصرامة", zh: "", fr: "Strictement collègues", ru: "Строго коллеги" },
    UiString { key: "achievement.unlocksna.desc", en: "Unlocked Severus Snape.", ar: "فتحت سيفيروس سناب", zh: "", fr: "Débloquer Severus Rogue.", ru: "Разблокирован Северус Снегг." },
    UiString { key: "achievement.overwhored.name", en: "Overwhored", ar: "إفساد كامل", zh: "", fr: "Survergondé", ru: "Полностью развращена" },
    UiString { key: "achievement.overwhored.desc", en: "Fully corrupted one of the girls.", ar: "أفسدت إحدى البنات بالكامل", zh: "", fr: "Corrompre complètement une des filles.", ru: "Полностью развратил одну из девочек." },
    UiString { key: "achievement.herstrip.name", en: "Dance lessons", ar: "دروس رقص", zh: "", fr: "Leçons de danse", ru: "Уроки танцев" },
    UiString { key: "achievement.herstrip.desc", en: "Allowed Hermione to dance naked in front of Snape.", ar: "سمحت لهيرميون بالرقص أمام سناب", zh: "", fr: "Autoriser Hermione à danser nue devant Rogue.", ru: "Позволил Гермионе танцевать обнаженной перед Снеггом." },
    UiString { key: "achievement.herkiss.name", en: "First Kiss", ar: "أول قبلة", zh: "", fr: "Premiers baisers", ru: "Первый поцелуй" },
    UiString { key: "achievement.herkiss.desc", en: "You made out with Hermione, or rather your cock did.", ar: "تقدمت علاقتك بهيرميون خطوة كبيرة", zh: "", fr: "Vous avez embrassé Hermione, enfin c'est plus votre bite qui l'a embrassé.", ru: "Ты целовался с Гермионой, вернее, твой член." },
    UiString { key: "achievement.hertits.name", en: "Boobs Lover", ar: "عاشق الجمال", zh: "", fr: "Vive les gros nichons", ru: "Любитель сисек" },
    UiString { key: "achievement.hertits.desc", en: "Stuck a dick between the valley of plenty.", ar: "تقدمت علاقتك بهيرميون أكثر", zh: "", fr: "Faire passer votre bite entre les vallées abondantes.", ru: "Засунул член между долиной изобилия." },
    UiString { key: "achievement.headlib.name", en: "Head Librarian", ar: "أمين المكتبة", zh: "", fr: "Silence à la bibliothèque", ru: "Главный библиотекарь" },
    UiString { key: "achievement.headlib.desc", en: "Had oral lessons with Hermione.", ar: "دروس خاصة مع هيرميون", zh: "", fr: "Donner une leçon orale à Hermione.", ru: "Провел оральные уроки с Гермионой." },
    UiString { key: "achievement.nerdgasm.name", en: "Nerdgasm", ar: "نشوة المثقف", zh: "", fr: "Intellorgasme", ru: "Нердгазм" },
    UiString { key: "achievement.nerdgasm.desc", en: "Done the deed with Hermione.", ar: "وصلت مع هيرميون إلى النهاية", zh: "", fr: "Fait la chose avec Hermione.", ru: "Сделал дело с Гермионой." },
    UiString { key: "achievement.start.name", en: "Welcome to Hogwarts!", ar: "أهلًا بك في هوجورتس", zh: "", fr: "Bienvenue à Poudlard!", ru: "Добро пожаловать в Хогвартс!" },
    UiString { key: "achievement.start.desc", en: "Finished the intro.", ar: "أنهيت المقدمة", zh: "", fr: "Finir l'introduction.", ru: "Завершил вступление." },
    UiString { key: "achievement.ending.name", en: "Bittersweet Farewell", ar: "وداع حلو مر", zh: "", fr: "Adieux doux-amer", ru: "Горько-сладкое прощание" },
    UiString { key: "achievement.ending.desc", en: "Reached the ending.", ar: "وصلت إلى النهاية", zh: "", fr: "Atteindre la fin.", ru: "Достиг концовки." },
    UiString { key: "achievement.satan.name", en: "Daddy Lucifer", ar: "الشيطان الأب", zh: "", fr: "Papa Lucifer", ru: "Папочка Люцифер" },
    UiString { key: "achievement.satan.desc", en: "Made a pact with the right devil.", ar: "عقدت صفقة مع الشيطان المناسب", zh: "", fr: "Faire un pacte avec le bon diable.", ru: "Заключил сделку с правильным дьяволом." },
    UiString { key: "achievement.vibin.name", en: "Just Vibin", ar: "على الموجة", zh: "", fr: "Vibrer", ru: "Просто вибрирую" },
    UiString { key: "achievement.vibin.desc", en: "Brought Hermione pure joy while she wore vibrators in front of her friends.", ar: "منحت هيرميون فرحة خالصة أمام صديقاتها", zh: "", fr: "Amener Hermione à son climax pendant quelle portait des vibromasseurs devant ses amis.", ru: "Доставил Гермионе чистую радость, пока она носила вибраторы перед своими друзьями." },
    UiString { key: "achievement.tittypotion.name", en: "Tig Ol' bitties", ar: "جرعة التكبير", zh: "", fr: "Paquebots à tribord", ru: "Большие сисечки" },
    UiString { key: "achievement.tittypotion.desc", en: "Used a potion to increase one's breast size to the max.", ar: "استخدمت جرعة تكبير حتى الحد الأقصى", zh: "", fr: "Utiliser une potion pour augmenter au maximum la taille des seins de quelqu'un.", ru: "Использовал зелье, чтобы увеличить размер груди до максимума." },
    UiString { key: "achievement.kittypotion.name", en: "Here kitty, kitty!", ar: "هنا يا قطة", zh: "", fr: "Pstpstpst!", ru: "Кис-кис-кис!" },
    UiString { key: "achievement.kittypotion.desc", en: "Hermione overdosed on polyjuice potion.", ar: "زادت هيرميون جرعة البوليجويس عن حدها", zh: "", fr: "Hermione a fait une overdose de Polynectar.", ru: "Гермиона передозировала оборотное зелье." },
    UiString { key: "achievement.daddy.name", en: "Who's your daddy?", ar: "من هو بابا", zh: "", fr: "Papaouté?", ru: "Кто твой папочка?" },
    UiString { key: "achievement.daddy.desc", en: "Been called a daddy.", ar: "نوديت بلقب بابا", zh: "", fr: "Vous faire appeler papounet.", ru: "Тебя назвали папочкой." },
    UiString { key: "achievement.knock.name", en: "*Knock* *knock*", ar: "طق طق", zh: "", fr: "*Toc* *toc*", ru: "*Тук* *тук*" },
    UiString { key: "achievement.knock.desc", en: "Told Hermione to fuck off.", ar: "طردت هيرميون من بابك", zh: "", fr: "Avoir envoyé chier Hermione.", ru: "Послал Гермиону на хер." },
    UiString { key: "achievement.pantiesfap.name", en: "I sneezed on them...", ar: "عطست عليها", zh: "", fr: "J'ai éternué dessus...", ru: "Я чихнул на них..." },
    UiString { key: "achievement.pantiesfap.desc", en: "Rubbed one out on someone's panties.", ar: "استخدمت غرضًا شخصيًا لغير غرضه", zh: "", fr: "Vous branler sur la culotte de quelqu'un.", ru: "Подрочил на чьи-то трусики." },
    UiString { key: "achievement.Cardwin.name", en: "Time to duel", ar: "وقت المبارزة", zh: "", fr: "L'heure... Du duel!", ru: "Время дуэли" },
    UiString { key: "achievement.Cardwin.desc", en: "Won a card game duel.", ar: "فزت في مبارزة كروت", zh: "", fr: "Gagner une partie de carte.", ru: "Выиграл карточную дуэль." },
    UiString { key: "achievement.mirror.name", en: "Mirror, mirror on the wall..", ar: "مرآة يا مرآة", zh: "", fr: "Miroir mon beau miroir..", ru: "Свет мой, зеркальце, скажи.." },
    UiString { key: "achievement.mirror.desc", en: "Found the Room of Requirements.", ar: "وجدت غرفة المتطلبات", zh: "", fr: "Trouver la Salle sur Demande.", ru: "Нашел Выручай-комнату." },
    UiString { key: "achievement.busted.name", en: "BUSTED!", ar: "انكشفت", zh: "", fr: "Pris en flag!", ru: "ПОЙМАН!" },
    UiString { key: "achievement.busted.desc", en: "Got busted for busting a nut.", ar: "ضبطت متلبسًا", zh: "", fr: "Vous faire prendre en flagrant délit d'orgasme.", ru: "Пойман за дрочкой." },
    UiString { key: "achievement.safetyfirst.name", en: "Safety First", ar: "السلامة أولًا", zh: "", fr: "La sécurité avant tout", ru: "Безопасность прежде всего" },
    UiString { key: "achievement.safetyfirst.desc", en: "Wore a condom when the time was right.", ar: "استخدمت الحماية في الوقت المناسب", zh: "", fr: "Porter un présentatif au bon moment.", ru: "Надел презерватив в нужный момент." },
    UiString { key: "achievement.puzzle.name", en: "Brainiac", ar: "العقل المدبر", zh: "", fr: "", ru: "Умник" },
    UiString { key: "achievement.puzzle.desc", en: "Solved an incredibly complex sliding tiles puzzle.", ar: "حللت لغز البلاطات المنزلقة المعقد", zh: "", fr: "Résoudre un puzzle à glissière incroyablement complexe.", ru: "Решил невероятно сложную головоломку с движущимися плитками." },
    UiString { key: "achievement.flashback.name", en: "Flashback", ar: "استرجاع", zh: "", fr: "Code Lyoko", ru: "Флешбэк" },
    UiString { key: "achievement.flashback.desc", en: "Rolled back to the future at the right moment.", ar: "رجعت بالمستقبل في اللحظة المناسبة", zh: "", fr: "Retourner dans le passé au bon moment.", ru: "Откатился в будущее в нужный момент." },
    UiString { key: "achievement.rome.name", en: "All roads lead to Rome", ar: "كل الطرق تؤدي إلى روما", zh: "", fr: "Toutes les routes mènent à Rome", ru: "Все дороги ведут в Рим" },
    UiString { key: "achievement.rome.desc", en: "Went back to where it all started.", ar: "عدت إلى حيث بدأ كل شيء", zh: "", fr: "Retourner là ou tout a commencé.", ru: "Вернулся туда, где все началось." },
    UiString { key: "achievement.cheater.name", en: "Once a cheat, always a cheat", ar: "غشاش دائمًا", zh: "", fr: "Tricheur un jour, tricheur toujours", ru: "" },
    UiString { key: "achievement.cheater.desc", en: "Get caught cheating red-handed.", ar: "ضبطت وأنت تغش", zh: "", fr: "Se faire prendre en flagrant délit de triche.", ru: "" },
    UiString { key: "minigame.duel_buttons.title", en: "Snape Duel", ar: "مبارزة سناب", zh: "斯内普决斗", fr: "Duel contre Rogue", ru: "Дуэль со Снейпом" },
    UiString { key: "minigame.duel_buttons.desc", en: "Choose a result", ar: "اختر النتيجة", zh: "选择结果", fr: "Choisissez un résultat", ru: "Выберите результат" },
    UiString { key: "minigame.puzzle_minigame.title", en: "Sliding Tiles Puzzle", ar: "لغز البلاطات", zh: "滑动拼图", fr: "Puzzle coulissant", ru: "Пятнашки" },
    UiString { key: "minigame.puzzle_minigame.desc", en: "Choose a result", ar: "اختر النتيجة", zh: "选择结果", fr: "Choisissez un résultat", ru: "Выберите результат" },
    UiString { key: "minigame.mirror_interface.title", en: "Mirror of Erised", ar: "مرآة إريسيد", zh: "厄里斯魔镜", fr: "Miroir du Riséd", ru: "Зеркало Еиналеж" },
    UiString { key: "minigame.mirror_interface.desc", en: "Scene replay is unavailable here", ar: "إعادة المشاهد مش متاحة هنا", zh: "此处无法回放场景", fr: "Relecture des scènes indisponible ici", ru: "Повтор сцен здесь недоступен" },
    UiString { key: "minigame.card_battle.title", en: "Card Duel", ar: "مبارزة الكروت", zh: "卡牌决斗", fr: "Duel de cartes", ru: "Карточная дуэль" },
    UiString { key: "minigame.card_battle.desc", en: "Choose a result", ar: "اختر النتيجة", zh: "选择结果", fr: "Choisissez un résultat", ru: "Выберите результат" },
    UiString { key: "minigame.deck_builder_screen.title", en: "Deck Builder", ar: "منشئ المجموعة", zh: "卡组构建", fr: "Créateur de deck", ru: "Конструктор колоды" },
    UiString { key: "minigame.deck_builder_screen.desc", en: "Build your deck", ar: "جهّز مجموعة الكروت", zh: "组建你的卡组", fr: "Composez votre deck", ru: "Соберите колоду" },
    UiString { key: "minigame.card_lootbox.title", en: "Card Pack", ar: "حزمة الكروت", zh: "卡包", fr: "Paquet de cartes", ru: "Набор карт" },
    UiString { key: "minigame.card_lootbox.desc", en: "Open a card pack", ar: "افتح حزمة كروت", zh: "打开一包卡牌", fr: "Ouvrez un paquet de cartes", ru: "Откройте набор карт" },
    UiString { key: "card.card_genie", en: "Genie", ar: "الجني", zh: "精灵", fr: "Génie", ru: "Джинн" },
    UiString { key: "card.card_snape", en: "Severus Snape", ar: "سناب", zh: "西弗勒斯 斯内普", fr: "Severus Rogue", ru: "Северус Снегг" },
    UiString { key: "card.card_dumbledore", en: "Albus Dumbledore", ar: "دمبلدور", zh: "阿不思 邓布利多", fr: "", ru: "Альбус Дамблдор" },
    UiString { key: "card.card_fred", en: "Fred Weasley", ar: "فريد", zh: "弗雷德·韦斯莱", fr: "Fred Weasley", ru: "Фред Уизли" },
    UiString { key: "card.card_george", en: "George Weasley", ar: "جورج", zh: "乔治·韦斯莱", fr: "George Weasley", ru: "Джордж Уизли" },
    UiString { key: "card.card_jasmine", en: "Princess Jasmine", ar: "الأميرة ياسمين", zh: "茉莉公主", fr: "Princesse Jasmine", ru: "Принцесса Жасмин" },
    UiString { key: "card.card_iris", en: "Iris", ar: "آيريس", zh: "艾丽丝", fr: "Iris", ru: "Ирис" },
    UiString { key: "card.card_azalea", en: "Azalea", ar: "أزاليا", zh: "杜鹃", fr: "Azalée", ru: "Азалия" },
    UiString { key: "card.card_dahlia", en: "Dahlia", ar: "داليا", zh: "大丽花", fr: "Dahlia", ru: "Далия" },
    UiString { key: "card.card_aladdin", en: "Aladdin", ar: "علاء الدين", zh: "阿拉丁", fr: "Aladdin", ru: "Аладдин" },
    UiString { key: "card.card_lilly", en: "Lilly", ar: "ليلي", zh: "莉莉", fr: "Lilly", ru: "Лилли" },
    UiString { key: "card.card_maslab", en: "Maslab", ar: "مصلاب", zh: "马斯拉布", fr: "Maslab", ru: "Маслаб" },
    UiString { key: "card.card_rasul", en: "Rasul", ar: "رسول", zh: "拉苏尔", fr: "Rasul", ru: "Расул" },
    UiString { key: "card.card_jafar", en: "Jafar", ar: "جعفر", zh: "贾方", fr: "Jafar", ru: "Джафар" },
    UiString { key: "card.card_santa", en: "Santa", ar: "بابا نويل", zh: "圣诞老人", fr: "Père Noël", ru: "Санта" },
    UiString { key: "card.card_her_schoolgirl", en: "Hermione Granger", ar: "هيرميون", zh: "赫敏 格兰杰", fr: "", ru: "Гермиона Грейнджер" },
    UiString { key: "card.card_her_librarian", en: "Hermione Granger", ar: "هيرميون أمينة المكتبة", zh: "赫敏 格兰杰", fr: "", ru: "Гермиона Грейнджер" },
    UiString { key: "card.card_sus_schoolgirl", en: "Susan Bones", ar: "سوزان بونز", zh: "苏珊 博恩斯", fr: "", ru: "Сьюзен Боунс" },
    UiString { key: "card.card_cho_schoolgirl", en: "Cho Chang", ar: "تشو تشانغ", zh: "张秋", fr: "", ru: "Чжоу Чанг" },
    UiString { key: "card.card_lun_schoolgirl", en: "Luna Lovegood", ar: "لونا لوفغود", zh: "卢娜 洛夫古德", fr: "", ru: "Полумна Лавгуд" },
    UiString { key: "card.card_item_badge", en: "SPEW Badge", ar: "شارة", zh: "SPEW 徽章", fr: "Badge SPEW", ru: "Значок SPEW" },
    UiString { key: "card.card_item_barbell", en: "Barbell piercing", ar: "قرط قضيب", zh: "杠铃穿孔", fr: "Piercing barbell", ru: "Пирсинг-штанга" },
    UiString { key: "card.card_item_beads", en: "Anal beads", ar: "خرز", zh: "肛门拉珠", fr: "Perles anales", ru: "Анальные бусы" },
    UiString { key: "card.card_item_bird", en: "Phoenix", ar: "العنقاء", zh: "凤凰", fr: "Phénix", ru: "Феникс" },
    UiString { key: "card.card_item_bookchairs", en: "Book of Chairs", ar: "كتاب الكراسي", zh: "椅子之书", fr: "Livre des chaises", ru: "Книга стульев" },
    UiString { key: "card.card_item_bookgala", en: "Book of Galadrier (Light ED)", ar: "كتاب جالادريل الخفيف", zh: "加拉德里尔之书（轻版）", fr: "Livre de Galadrier (éd. légère)", ru: "Книга Галадриэль (лёгкое изд.)" },
    UiString { key: "card.card_item_bookgala2", en: "Book of Galadriel (Hardcore ED)", ar: "كتاب جالادريل الثقيل", zh: "加拉德里尔之书（重版）", fr: "Livre de Galadriel (éd. hardcore)", ru: "Книга Галадриэль (жёсткое изд.)" },
    UiString { key: "card.card_item_bookwaifu", en: "Waifu Book", ar: "كتاب الوايفو", zh: "老婆之书", fr: "Livre waifu", ru: "Книга вайфу" },
    UiString { key: "card.card_item_broom", en: "Modified Nimbus 2000", ar: "مكنسة معدلة", zh: "改装光轮2000", fr: "Nimbus 2000 modifié", ru: "Модифицированный Нимбус-2000" },
    UiString { key: "card.card_item_bdsm", en: "BDSM Kit", ar: "طقم خاص", zh: "BDSM 套装", fr: "Kit BDSM", ru: "Набор BDSM" },
    UiString { key: "card.card_item_condoms", en: "Pack of condoms", ar: "علبة واقيات", zh: "一包避孕套", fr: "Paquet de préservatifs", ru: "Упаковка презервативов" },
    UiString { key: "card.card_item_desk", en: "Office desk", ar: "مكتب", zh: "办公桌", fr: "Bureau", ru: "Офисный стол" },
    UiString { key: "card.card_item_dildo", en: "Magical Dildo", ar: "لعبة سحرية", zh: "魔法假阳具", fr: "Godemichet magique", ru: "Волшебный дилдо" },
    UiString { key: "card.card_item_doll", en: "Sex Doll", ar: "دمية", zh: "性玩偶", fr: "Poupée sexuelle", ru: "Секс-кукла" },
    UiString { key: "card.card_item_elf", en: "House-Elf", ar: "قزم المنزل", zh: "家养小精灵", fr: "Elfe de maison", ru: "Домовой эльф" },
    UiString { key: "card.card_item_eromag", en: "Erotic Magazine", ar: "مجلة مثيرة", zh: "情色杂志", fr: "Magazine érotique", ru: "Эротический журнал" },
    UiString { key: "card.card_item_girlmag", en: "Girly Magazine", ar: "مجلة بنات", zh: "少女杂志", fr: "Magazine pour filles", ru: "Женский журнал" },
    UiString { key: "card.card_item_hat", en: "Sorting Hat", ar: "قبعة التصنيف", zh: "分院帽", fr: "Choixpeau", ru: "Распределяющая шляпа" },
    UiString { key: "card.card_item_lingerie", en: "Lingerie", ar: "ملابس داخلية", zh: "内衣", fr: "Lingerie", ru: "Нижнее бельё" },
    UiString { key: "card.card_item_lipstick", en: "Lipstick (Red)", ar: "أحمر شفاه", zh: "口红（红色）", fr: "Rouge à lèvres (rouge)", ru: "Помада (красная)" },
    UiString { key: "card.card_item_lube", en: "Jar of lubricant", ar: "برطمان مزلق", zh: "一罐润滑剂", fr: "Pot de lubrifiant", ru: "Банка смазки" },
    UiString { key: "card.card_item_owl", en: "Stuffed Owl", ar: "بومة محشوة", zh: "猫头鹰玩偶", fr: "Chouette en peluche", ru: "Плюшевая сова" },
    UiString { key: "card.card_item_plugs", en: "Set of anal plugs", ar: "طقم سدادات", zh: "一套肛塞", fr: "Ensemble de plugs", ru: "Набор анальных пробок" },
    UiString { key: "card.card_item_pornmag", en: "Porno Magazine", ar: "مجلة إباحية", zh: "色情杂志", fr: "Magazine porno", ru: "Порножурнал" },
    UiString { key: "card.card_item_potions", en: "Batch of Potions", ar: "جرعات", zh: "一批药水", fr: "Lot de potions", ru: "Партия зелий" },
    UiString { key: "card.card_item_scroll", en: "Forbidden Scroll", ar: "لفافة ممنوعة", zh: "禁忌卷轴", fr: "Parchemin interdit", ru: "Запретный свиток" },
    UiString { key: "card.card_item_stockings", en: "Pair of stockings", ar: "جوارب", zh: "一双长袜", fr: "Paire de bas", ru: "Пара чулок" },
    UiString { key: "card.card_item_strapon", en: "Thestral Strap-on", ar: "حزام ثيسترال", zh: "夜骐束带", fr: "Gode-ceinture Sombral", ru: "Страпон-Фестрал" },
    UiString { key: "card.card_item_sweets", en: "Pack of Sweets", ar: "علبة حلويات", zh: "一包糖果", fr: "Paquet de bonbons", ru: "Упаковка сладостей" },
    UiString { key: "card.card_item_wine", en: "Bottle of wine", ar: "زجاجة نبيذ", zh: "一瓶酒", fr: "Bouteille de vin", ru: "Бутылка вина" },
    UiString { key: "mirror.tag.all", en: "All", ar: "الكل", zh: "全部", fr: "Tout", ru: "Все" },
    UiString { key: "mirror.tag.fetish", en: "Fetish", ar: "فيتيش", zh: "恋物癖", fr: "Fétiche", ru: "Фетиш" },
    UiString { key: "mirror.tag.flashing", en: "Flashing", ar: "تعري", zh: "裸露", fr: "Exhibitionnisme", ru: "Эксгибиционизм" },
    UiString { key: "mirror.tag.humorous", en: "Humorous", ar: "كوميدي", zh: "幽默", fr: "Humoristique", ru: "Юмор" },
    UiString { key: "mirror.tag.noir", en: "Noir", ar: "نوار", zh: "黑色幽默", fr: "", ru: "Нуар" },
    UiString { key: "mirror.tag.seasonal", en: "Seasonal", ar: "موسمي", zh: "节日", fr: "Saisonnier", ru: "Сезонное" },
    UiString { key: "mirror.tag.sexual", en: "Sexual", ar: "جنسي", zh: "性行为", fr: "Sexuel", ru: "Сексуальное" },
    UiString { key: "mirror.mr_ev_WPIIA.name", en: "Whose points is it anyway?", ar: "نقاط مين دي أصلًا؟", zh: "天外飞来一分?", fr: "", ru: "Чьи это вообще очки?" },
    UiString { key: "mirror.mr_ev_WPIIA.desc", en: "A parody of the famous game show", ar: "محاكاة ساخرة لبرنامج المسابقات الشهير", zh: "对著名游戏节目的戏仿", fr: "Une parodie du célèbre jeu télévisé", ru: "Пародия на знаменитое игровое шоу" },
    UiString { key: "mirror.mr_ev_GHE.name", en: "The Genie, the desk, and the door", ar: "الجني والمكتب والباب", zh: "精灵,桌子,和门", fr: "Le Génie, le bureau, et la porte", ru: "Джинн, стол и дверь" },
    UiString { key: "mirror.mr_ev_GHE.desc", en: "You try to understand how people know when you call them", ar: "بتحاول تفهم الناس بتعرف منين لما تناديهم", zh: "你试图弄清人们如何知道你叫他们", fr: "Vous essayez de comprendre comment les gens savent quand vous les appelez", ru: "Вы пытаетесь понять, как люди узнают, когда вы их зовёте" },
    UiString { key: "mirror.mr_ev_AOC.name", en: "An odd circumstance", ar: "ظرف غريب", zh: "奇怪的情况", fr: "Une circonstance étrange", ru: "Странное обстоятельство" },
    UiString { key: "mirror.mr_ev_AOC.desc", en: "You meet a mysterious girl who seems to know you well", ar: "بتقابل بنت غامضة شكلها تعرفك كويس", zh: "你遇见一个似乎很了解你的神秘女孩", fr: "Vous rencontrez une fille mystérieuse qui semble bien vous connaître", ru: "Вы встречаете загадочную девушку, которая, кажется, хорошо вас знает" },
    UiString { key: "mirror.mr_ev_ABTTD.name", en: "A bad time to disrobe", ar: "وقت وحش للتعري", zh: "脱得不是时候", fr: "Le mauvais moment pour se déshabiller", ru: "Неудачное время для раздевания" },
    UiString { key: "mirror.mr_ev_ABTTD.desc", en: "You have an invisibility cloak and you use it well", ar: "معاك عباية إخفاء وبتستغلها كويس", zh: "你有一件隐形斗篷，而且用得很好", fr: "Vous avez une cape d'invisibilité et vous l'utilisez bien", ru: "У вас есть мантия-невидимка, и вы хорошо ею пользуетесь" },
    UiString { key: "mirror.mr_ev_ASOC.name", en: "A spaced out conversation", ar: "حوار على الماشي", zh: "断断续续的谈话", fr: "Une discussion profonde", ru: "Разговор не от мира сего" },
    UiString { key: "mirror.mr_ev_ASOC.desc", en: "You and Snape have a serious talk", ar: "إنت وسناب بتتكلموا بجد شوية", zh: "你和斯内普认真谈了谈", fr: "Vous et Rogue avez une conversation sérieuse", ru: "Вы со Снейпом серьёзно поговорили" },
    UiString { key: "mirror.mr_ev_ABAS.name", en: "Booty at sea", ar: "غنيمة في البحر", zh: "海上战利品", fr: "Butin au large", ru: "Добыча в море" },
    UiString { key: "mirror.mr_ev_ABAS.desc", en: "You imagine yourself a great pirate and relive your best times with Hermione", ar: "بتتخيل نفسك قرصان عظيم وبتعيد أحلى أوقاتك مع هيرميون", zh: "你想象自己是伟大的海盗，重温与赫敏最美好的时光", fr: "Vous vous imaginez en grand pirate et revivez vos meilleurs moments avec Hermione", ru: "Вы представляете себя великим пиратом и переживаете лучшие моменты с Гермионой" },
    UiString { key: "mirror.mr_ev_AXmasTale.name", en: "A Christmas Tale", ar: "حكاية كريسماس", zh: "圣诞故事", fr: "Un conte de Noël", ru: "Рождественская история" },
    UiString { key: "mirror.mr_ev_AXmasTale.desc", en: "An unexpected visit at a time of need", ar: "زيارة مفاجئة في وقت الحاجة", zh: "需要时的一次意外拜访", fr: "Une visite inattendue en cas de besoin", ru: "Неожиданный визит в трудную минуту" },
    UiString { key: "mirror.mr_ev_AXmasTale2.name", en: "Santa's Little Helper", ar: "مساعد سانتا الصغير", zh: "圣诞老人的小小助手", fr: "Le petit remontant du père Noël", ru: "Маленький помощник Санты" },
    UiString { key: "mirror.mr_ev_AXmasTale2.desc", en: "The tall, grumpy man is about to get his gift", ar: "الراجل الطويل العبوس على وشك ياخد هديته", zh: "高大暴躁的男人即将收到礼物", fr: "L'homme grand et grincheux va recevoir son cadeau", ru: "Высокий ворчливый мужчина вот-вот получит подарок" },
    UiString { key: "mirror.mr_ev_PaH.name", en: "Previously at Hogwarts", ar: "سابقًا في هوجوورتس", zh: "霍格沃茨前情提要", fr: "Précédemment à Poudlard", ru: "Ранее в Хогвартсе" },
    UiString { key: "mirror.mr_ev_PaH.desc", en: "Snape tries to find a solution to his anger and finds himself back in the headmaster's office", ar: "سناب بيحاول يلاقي حل لغضبه وبيلاقي نفسه تاني في مكتب المدير", zh: "斯内普试图解决愤怒，却发现自己回到了校长办公室", fr: "Rogue cherche une solution à sa colère et se retrouve dans le bureau du directeur", ru: "Снейп ищет выход из гнева и снова оказывается в кабинете директора" },
    UiString { key: "mirror.mr_ev_PR.name", en: "Panty Raid", ar: "غارة الملابس الداخلية", zh: "内裤突袭", fr: "Opération Culotte", ru: "Налет за трусиками" },
    UiString { key: "mirror.mr_ev_PR.desc", en: "You ask Hermione to go and collect the girls' underwear", ar: "بتطلب من هيرميون تطلع تجمع ملابس البنات الداخلية", zh: "你让赫敏去收集女孩们的内衣", fr: "Vous demandez à Hermione d'aller collecter les sous-vêtements des filles", ru: "Вы просите Гермиону собрать нижнее бельё девушек" },
    UiString { key: "mirror.mr_ev_EFP.name", en: "Eating for pleasure", ar: "الأكل للمتعة", zh: "吃喝玩乐", fr: "Manger pour le plaisir", ru: "Еда ради удовольствия" },
    UiString { key: "mirror.mr_ev_EFP.desc", en: "You get hungry and decide to eat something", ar: "بتجوع وبتقرر تاكل حاجة", zh: "你饿了，决定吃点东西", fr: "Vous avez faim et décidez de manger quelque chose", ru: "Вы проголодались и решили что-нибудь съесть" },
    UiString { key: "mirror.mr_ev_SNR.name", en: "Suck & Run", ar: "مص واهرب", zh: "边嗦边跑", fr: "Suce et Cours", ru: "Отсоси и беги" },
    UiString { key: "mirror.mr_ev_SNR.desc", en: "Someone or something is draining the students' life", ar: "حد أو حاجة بتمص حياة الطلبة", zh: "某人或某物在吸取学生的生命", fr: "Quelqu'un ou quelque chose draine la vie des élèves", ru: "Кто-то или что-то высасывает жизнь из учеников" },
    UiString { key: "mirror.mr_ev_BD.name", en: "Biggus Dickus", ar: "بيجوس ديكوس", zh: "达基霸", fr: "", ru: "Члениус Огроменус" },
    UiString { key: "mirror.mr_ev_BD.desc", en: "Hermione comes to you with a strange request", ar: "هيرميون جاية لك بطلب غريب", zh: "赫敏带着奇怪的请求来找你", fr: "Hermione vient à vous avec une demande étrange", ru: "Гермиона приходит к вам со странной просьбой" },
    UiString { key: "mirror.mr_ev_NSGE.name", en: "A not so great escape", ar: "هروب مش عظيم أوي", zh: "一次不那么伟大的逃亡", fr: "Une pas si grande échappée", ru: "Не очень удачный побег" },
    UiString { key: "mirror.mr_ev_NSGE.desc", en: "You find yourself in a small trouble", ar: "بتلاقي نفسك في ورطة صغيرة", zh: "你陷入了小麻烦", fr: "Vous vous retrouvez dans un petit ennui", ru: "Вы попадаете в небольшую неприятность" },
    UiString { key: "mirror.mr_ev_WC.name", en: "A white Christmas", ar: "كريسماس أبيض", zh: "白色圣诞节", fr: "Noël blanc", ru: "Белое Рождество" },
    UiString { key: "mirror.mr_ev_WC.desc", en: "The Genie is not happy with the narration and decides to take matters into his own hands", ar: "الجني مش مبسوط من السرد وبيقرر ياخد الأمور في إيده", zh: "精灵对叙述不满，决定亲自处理", fr: "Le Génie n'est pas content de la narration et décide de prendre les choses en main", ru: "Джинн недоволен повествованием и решает взять дело в свои руки" },
    UiString { key: "mirror.mr_ev_BBB.name", en: "Blueballing bad", ar: "إحباط وحش", zh: "绝命技师", fr: "", ru: "Жестокий облом" },
    UiString { key: "mirror.mr_ev_BBB.desc", en: "In a parallel world the Genie never followed his desires", ar: "في عالم موازي الجني عمره ما مشي ورا رغباته", zh: "在平行世界里，精灵从未追随自己的欲望", fr: "Dans un monde parallèle, le Génie n'a jamais suivi ses désirs", ru: "В параллельном мире Джинн никогда не следовал своим желаниям" },
    UiString { key: "mirror.mr_ev_GCW.name", en: "Genie's Christmas Wish", ar: "أمنية الجني في الكريسماس", zh: "精灵的圣诞愿望", fr: "Le souhait de Noël du Génie", ru: "Рождественское желание Джинна" },
    UiString { key: "mirror.mr_ev_GCW.desc", en: "You got your gift this year?", ar: "جبت هديتك السنة دي؟", zh: "你今年收到礼物了吗？", fr: "Vous avez eu votre cadeau cette année ?", ru: "Вы получили свой подарок в этом году?" },
    UiString { key: "mg.banter.her_after.0", en: "I studied all these moves!", ar: "أنا درست كل الحركات دي!", zh: "我研究过所有这些招式！", fr: "J'ai étudié tous ces coups !", ru: "Я изучила все эти ходы!" },
    UiString { key: "mg.banter.her_after.1", en: "You won't beat me that easily!", ar: "مش هتغلبني بسهولة كده!", zh: "你没那么容易赢我！", fr: "Tu ne me battras pas si facilement !", ru: "Так легко меня не победить!" },
    UiString { key: "mg.banter.her_after.2", en: "My calculations say I will win!", ar: "حساباتي بتقول إني هكسب!", zh: "我的计算说我会赢！", fr: "Mes calculs disent que je vais gagner !", ru: "Мои расчёты говорят, что я выиграю!" },
    UiString { key: "mg.banter.snape_after.0", en: "My intellect outclasses your magic…", ar: "ذكائي متفوق على سحرك…", zh: "我的智慧胜过你的魔法…", fr: "Mon intellect surpasse ta magie…", ru: "Мой интеллект превосходит твою магию…" },
    UiString { key: "mg.banter.snape_after.1", en: "I will celebrate with a bottle of your wine after I win", ar: "هحتفل بزجاجة من نبيذك بعد ما أكسب", zh: "赢了之后我要用你的酒庆祝", fr: "Je célébrerai avec une bouteille de ton vin après ma victoire", ru: "После победы отпраздную бутылкой твоего вина" },
    UiString { key: "mg.banter.snape_after.2", en: "Your cards are as cheap as their owner", ar: "كروتك دي رخيصة زي صاحبها", zh: "你的卡和主人一样廉价", fr: "Tes cartes sont aussi bon marché que leur propriétaire", ru: "Твои карты так же дёшевы, как их владелец" },
    UiString { key: "mg.banter.twins_after.0", en: "Our cards were printed just yesterday!", ar: "كروتنا لسه مطبوعة امبارح!", zh: "我们的卡昨天才印好！", fr: "Nos cartes ont été imprimées hier !", ru: "Наши карты напечатали только вчера!" },
    UiString { key: "mg.banter.twins_after.1", en: "We activated the twin psychic link!", ar: "فعّلنا الرابط النفسي بين التوأم!", zh: "我们激活了双胞胎心灵感应！", fr: "Nous avons activé le lien psychique des jumeaux !", ru: "Мы активировали психическую связь близнецов!" },
    UiString { key: "mg.banter.twins_after.2", en: "Our profits are sweet… and winning is sweeter!", ar: "أرباحنا حلوة… والمكسب أحلى!", zh: "利润很甜…胜利更甜！", fr: "Nos profits sont doux… et la victoire encore plus !", ru: "Наша прибыль сладка… а победа ещё слаще!" },
    UiString { key: "shop.ui.inventory", en: "Inventory", ar: "المخزون", zh: "库存", fr: "Inventaire", ru: "Инвентарь" },
    UiString { key: "shop.ui.item_store", en: "Item Store", ar: "محل الأغراض", zh: "物品商店", fr: "Boutique d'objets", ru: "Магазин предметов" },
    UiString { key: "shop.ui.clothing_store", en: "Clothing Store", ar: "محل الملابس", zh: "服装店", fr: "Boutique de vêtements", ru: "Магазин одежды" },
    UiString { key: "shop.ui.wardrobe", en: "Wardrobe", ar: "خزانة الملابس", zh: "衣柜", fr: "Garde-robe", ru: "Гардероб" },
    UiString { key: "shop.ui.Buy", en: "Buy", ar: "اشتري", zh: "购买", fr: "Acheter", ru: "Купить" },
    UiString { key: "shop.ui.Sell", en: "Sell", ar: "بيع", zh: "出售", fr: "Vendre", ru: "Продать" },
    UiString { key: "shop.ui.Discuss", en: "Discuss", ar: "ناقش", zh: "讨论", fr: "Discuter", ru: "Обсудить" },
    UiString { key: "shop.ui.Checkout", en: "Checkout", ar: "الدفع", zh: "结账", fr: "Règlement", ru: "Оформить заказ" },
    UiString { key: "shop.ui.Exit", en: "Exit", ar: "خروج", zh: "返回", fr: "Quitter", ru: "Выход" },
    UiString { key: "shop.ui.Use", en: "Use", ar: "استخدم", zh: "使用", fr: "Utiliser", ru: "Использовать" },
    UiString { key: "shop.ui.Give", en: "Give", ar: "اعطي", zh: "给予", fr: "Donner", ru: "Подарить" },
    UiString { key: "shop.ui.Equip", en: "Equip", ar: "تجهيز", zh: "应用", fr: "Équiper", ru: "Надеть" },
    UiString { key: "shop.ui.Unequip", en: "Unequip", ar: "خلع", zh: "取消应用", fr: "Déséquiper", ru: "Снять" },
    UiString { key: "shop.ui.gold", en: "Gold", ar: "دهب", zh: "金币", fr: "Or", ru: "Золото" },
    UiString { key: "shop.ui.tokens", en: "Tokens", ar: "عملات", zh: "代币", fr: "Jetons", ru: "Токены" },
    UiString { key: "shop.ui.owned", en: "Owned", ar: "عندك", zh: "已拥有", fr: "Possédé", ru: "В наличии" },
    UiString { key: "shop.ui.price", en: "Price", ar: "السعر", zh: "价格", fr: "Prix", ru: "Цена" },
    UiString { key: "shop.ui.add_to_cart", en: "Add to Cart", ar: "ضيف للعربية", zh: "加入购物车", fr: "Ajouter au panier", ru: "В корзину" },
    UiString { key: "shop.ui.remove_from_cart", en: "Remove from Cart", ar: "شيل من العربية", zh: "从购物车移除", fr: "Retirer du panier", ru: "Убрать из корзины" },
    UiString { key: "shop.ui.fast_delivery", en: "Fast Delivery", ar: "توصيل سريع", zh: "快速交货", fr: "Livraison rapide", ru: "Быстрая доставка" },
    UiString { key: "shop.item.galadriel1_ITEM.name", en: "Tome 1: The Tale of Galadriel", ar: "المجلد 1: حكاية جالادرييل", zh: "加拉德里尔的故事 第一部", fr: "", ru: "Том 1: Сказание о Галадриэль" },
    UiString { key: "shop.item.galadriel1_ITEM.desc", en: "This book tells the story of an elven princess who defies the traditions of her people and chooses to forge her own destiny.\nEffect: Improves imagination.", ar: "الكتاب ده بيحكي قصة أميرة إلفية بتتحدى تقاليد شعبها وتختار تصنع مصيرها بنفسها.\nالتأثير: بيحسن الخيال.", zh: "这本书讲述了一个精灵公主的故事,她挑战了她的人民的传统,选择了自己的命运.\n效果：提高想象力.", fr: "", ru: "Эта книга рассказывает историю эльфийской принцессы, которая бросает вызов традициям своего народа и решает сама ковать свою судьбу.\nЭффект: Улучшает воображение." },
    UiString { key: "shop.type.books", en: "Books", ar: "كتب", zh: "书", fr: "Livres", ru: "Книги" },
    UiString { key: "shop.item.galadriel2_ITEM.name", en: "Tome 2: The Tale of Galadriel", ar: "المجلد 2: حكاية جالادرييل", zh: "加拉德里尔的故事 第二部", fr: "", ru: "Том 2: Сказание о Галадриэль" },
    UiString { key: "shop.item.galadriel2_ITEM.desc", en: "This is a continuation on the story of the elven princess who defies the tradition, with a twist.\nEffect: Improves imagination.", ar: "ده تكملة لحكاية الأميرة الإلفية اللي بتتحدى التقاليد، مع مفاجأة.\nالتأثير: بيحسن الخيال.", zh: "这本书讲述了一个精灵公主的故事,她挑战了她的人民的传统,选择了自己的命运.\n效果：提高想象力.", fr: "", ru: "Это продолжение истории эльфийской принцессы, бросившей вызов традициям, с неожиданным поворотом.\nЭффект: Улучшает воображение." },
    UiString { key: "shop.item.gameofchairs1_ITEM.name", en: "Tome 1: Game of Chairs", ar: "المجلد 1: لعبة الكراسي", zh: "椅子的游戏：第一部", fr: "", ru: "Том 1: Игра Стульев" },
    UiString { key: "shop.item.gameofchairs1_ITEM.desc", en: "An epic tale of betrayal, murder and rape. Then some more murder, some more betrayal and some more rape.", ar: "حكاية ملحمية عن الخيانة والقتل والاغتصاب. وبعدين شوية قتل كمان، وشوية خيانة كمان، وشوية اغتصاب كمان.", zh: "关于背叛、谋杀和强奸的史诗故事.然后是更多的背叛,更多的谋杀,更多的强奸.\n效果：提高想象力.", fr: "", ru: "Эпическая история предательства, убийств и изнасилований. Затем еще больше убийств, еще больше предательства и еще больше изнасилований." },
    UiString { key: "shop.item.gameofchairs2_ITEM.name", en: "Tome 2: Game of Chairs", ar: "المجلد 2: لعبة الكراسي", zh: "椅子的游戏：第二部", fr: "", ru: "Том 2: Игра Стульев" },
    UiString { key: "shop.item.gameofchairs2_ITEM.desc", en: "An epic tale of betrayal, murder and rape. Then some more murder, some more betrayal and some more rape.", ar: "حكاية ملحمية عن الخيانة والقتل والاغتصاب. وبعدين شوية قتل كمان، وشوية خيانة كمان، وشوية اغتصاب كمان.", zh: "关于背叛、谋杀和强奸的史诗故事.然后是更多的背叛,更多的谋杀,更多的强奸.\n效果：提高想象力.", fr: "", ru: "Эпическая история предательства, убийств и изнасилований. Затем еще больше убийств, еще больше предательства и еще больше изнасилований." },
    UiString { key: "shop.item.gameofchairs3_ITEM.name", en: "Tome 3: Game of Chairs", ar: "المجلد 3: لعبة الكراسي", zh: "椅子的游戏：第三部", fr: "", ru: "Том 3: Игра Стульев" },
    UiString { key: "shop.item.gameofchairs3_ITEM.desc", en: "An epic tale of betrayal, murder and rape. Then some more murder, some more betrayal and some more rape.", ar: "حكاية ملحمية عن الخيانة والقتل والاغتصاب. وبعدين شوية قتل كمان، وشوية خيانة كمان، وشوية اغتصاب كمان.", zh: "关于背叛、谋杀和强奸的史诗故事.然后是更多的背叛,更多的谋杀,更多的强奸.\n效果：提高想象力.", fr: "", ru: "Эпическая история предательства, убийств и изнасилований. Затем еще больше убийств, еще больше предательства и еще больше изнасилований." },
    UiString { key: "shop.item.my_dear_waifu_ITEM.name", en: "My Dear Waifu", ar: "حبيبتي الوايفو", zh: "我亲爱的老婆", fr: "", ru: "Моя дорогая Вайфу" },
    UiString { key: "shop.item.my_dear_waifu_ITEM.desc", en: "Relive the glory of your high school days and find your ultimate \"waifu\".{size=-3}\n\nEnding 01 {unicode}✘{/unicode}\nEnding 02 {unicode}✘{/unicode}\nEnding 03 {unicode}✘{/unicode}\nEnding 04 {unicode}✘{/unicode}\nEnding 05 {unicode}✘{/unicode}{/size}", ar: "عِش مجد أيام المدرسة الثانوية ووجد \"وايفو\"ك المثالية.{size=-3}\n\nنهاية 01 {unicode}✘{/unicode}\nنهاية 02 {unicode}✘{/unicode}\nنهاية 03 {unicode}✘{/unicode}\nنهاية 04 {unicode}✘{/unicode}\nنهاية 05 {unicode}✘{/unicode}{/size}", zh: "重温你高中时代的荣耀.你的妹妹谢伊,史蒂文斯老师,还是神秘的图书馆女孩?谁会成为你最后的 \"老婆\".{size=-3}\n\n结局 01 {unicode}✘{/unicode}\n结局 02 {unicode}✘{/unicode}\n结局 03 {unicode}✘{/unicode}\n结局 04 {unicode}✘{/unicode}\n结局 05 {unicode}✘{/unicode}{/size}\n效果：提高想象力.", fr: "", ru: "Оживите славу своих школьных дней и найдите свою идеальную \"вайфу\".{size=-3}\n\nКонцовка 01 {unicode}✘{/unicode}\nКонцовка 02 {unicode}✘{/unicode}\nКонцовка 03 {unicode}✘{/unicode}\nКонцовка 04 {unicode}✘{/unicode}\nКонцовка 05 {unicode}✘{/unicode}{/size}" },
    UiString { key: "shop.item.agrabah_poster_ITEM.name", en: "Agrabah Poster", ar: "بوستر أغرابا", zh: "阿格拉巴海报", fr: "Poster d'Agrabah", ru: "Плакат Аграбы" },
    UiString { key: "shop.item.agrabah_poster_ITEM.desc", en: "A remnant of a distant land and memories about different times. A reminder for when you just want to ponder about what could've been.", ar: "بقايا من أرض بعيدة وذكريات عن أوقات مختلفة. تذكير لليوم اللي عايز بس تفكر في اللي كان ممكن يحصل.", zh: "远方的遗迹和不同时代的记忆. 提醒您何时只想思考可能发生的事情.", fr: "Un vestige d'une terre lointaine et des souvenirs d'un autre temps. De quoi vous remémorer et imaginer un futur différent.", ru: "Остаток далекой земли и воспоминания о других временах. Напоминание для тех моментов, когда просто хочется поразмышлять о том, что могло бы быть." },
    UiString { key: "shop.type.decorations", en: "Decorations", ar: "ديكور", zh: "装饰", fr: "Décorations", ru: "Украшения" },
    UiString { key: "shop.item.gryffindor_poster_ITEM.name", en: "Gryffindor Poster", ar: "بوستر جريفندور", zh: "格兰芬多海报", fr: "Poster de Gryffondor", ru: "Плакат Гриффиндора" },
    UiString { key: "shop.item.gryffindor_poster_ITEM.desc", en: "Make your stance that you support the house of Gryffindor with this themed poster.", ar: "اعبر عن دعمك لبيت جريفندور مع البوستر ده.", zh: "用这张主题海报表明你支持格兰芬多学院的立场.", fr: "Prenez position pour soutenir la maison de Gryffindor avec cette affiche à thème.", ru: "Покажите свою позицию, что вы поддерживаете факультет Гриффиндор, с помощью этого тематического плаката." },
    UiString { key: "shop.item.ravenclaw_poster_ITEM.name", en: "Ravenclaw Poster", ar: "بوستر ريفنكلو", zh: "拉文克劳海报", fr: "Poster de Serdaigle", ru: "Плакат Когтеврана" },
    UiString { key: "shop.item.ravenclaw_poster_ITEM.desc", en: "Make your stance that you support the house of Ravenclaw with this themed poster.", ar: "اعبر عن دعمك لبيت ريفنكلو مع البوستر ده.", zh: "用这张主题海报表明你支持拉文克劳学院的立场.", fr: "Prenez position pour soutenir la maison de Ravenclaw avec cette affiche à thème.", ru: "Покажите свою позицию, что вы поддерживаете факультет Когтевран, с помощью этого тематического плаката." },
    UiString { key: "shop.item.hufflepuff_poster_ITEM.name", en: "Hufflepuff Poster", ar: "بوستر هافلباف", zh: "赫奇帕奇海报", fr: "Poster de Poufsouffle", ru: "Плакат Пуффендуя" },
    UiString { key: "shop.item.hufflepuff_poster_ITEM.desc", en: "Make your stance that you support the house of Hufflepuff with this themed poster.", ar: "اعبر عن دعمك لبيت هافلباف مع البوستر ده.", zh: "用这张主题海报表明你支持赫奇帕奇学院的立场.", fr: "Prenez position pour soutenir la maison de Poufsouffle avec cette affiche à thème.", ru: "Покажите свою позицию, что вы поддерживаете факультет Пуффендуй, с помощью этого тематического плаката." },
    UiString { key: "shop.item.slytherin_poster_ITEM.name", en: "Slytherin Poster", ar: "بوستر سليذرين", zh: "斯莱特林海报", fr: "Poster de Serpentard", ru: "Плакат Слизерина" },
    UiString { key: "shop.item.slytherin_poster_ITEM.desc", en: "Make your stance that you support the house of Slytherin with this themed poster.", ar: "اعبر عن دعمك لبيت سليذرين مع البوستر ده.", zh: "用这张主题海报表明你支持斯莱特林学院的立场.", fr: "Prenez position pour soutenir la maison de Serpentard avec cette affiche à thème.", ru: "Покажите свою позицию, что вы поддерживаете факультет Слизерин, с помощью этого тематического плаката." },
    UiString { key: "shop.item.hermione_poster_ITEM.name", en: "Hermione Poster", ar: "بوستر هيرميون", zh: "赫敏海报", fr: "Poster d'Hermione", ru: "Плакат Гермионы" },
    UiString { key: "shop.item.hermione_poster_ITEM.desc", en: "A little lewdness for the office. Don't worry, with a special illusion charm no one but you will notice a thing...", ar: "شوية وقاحة للمكتب. متقلقش، بسحر خداع خاص مفيش حد غيرك هيلاحظ حاجة...", zh: "为办公室增添些淫荡气息.放心,有特殊的幻术在,只有你能注意到...", fr: "Un peu d'obscénité pour le bureau. Ne vous inquiétez pas, avec une illusion spéciale, personne à par vous pouvez le voir...", ru: "Немного непристойности для кабинета. Не волнуйтесь, со специальным иллюзорным заклинанием никто, кроме вас, ничего не заметит..." },
    UiString { key: "shop.item.harlot_poster_ITEM.name", en: "Hogwarts' Harlot Poster", ar: "بوستر عاهرة هوجوورتس", zh: "霍格沃茨的妓女海报", fr: "Affiche de la courtisane de Poudlard", ru: "Плакат 'Хогвартская Шлюха'" },
    UiString { key: "shop.item.harlot_poster_ITEM.desc", en: "Hogwarts' Harlot showing off her true colours at last with this special poster... Illusion charm included...", ar: "عاهرة هوجوورتس بتوري ألوانها الحقيقية أخيرًا مع البوستر الخاص ده... سحر الخداع مشمول...", zh: "霍格沃茨的妓女终于用这张特别的海报展示了她的真面目...已施展幻术...", fr: "La courtisane de Poudlard montre enfin ses vraies couleurs avec cette affiche spéciale... Sort d'illusion inclus...", ru: "Хогвартская Шлюха наконец-то показывает свое истинное лицо на этом особом плакате... Иллюзорное заклинание включено..." },
    UiString { key: "shop.item.stripper_poster_ITEM.name", en: "Stripper Poster", ar: "بوستر ستريبير", zh: "脱衣舞娘海报", fr: "Poster de strip-teaseuse", ru: "Плакат Стриптизерши" },
    UiString { key: "shop.item.stripper_poster_ITEM.desc", en: "Hermione showing off how to work the pole... Illusion charm included...", ar: "هيرميون بتوري إزاي تشتغل على العمود... سحر الخداع مشمول...", zh: "赫敏在展示应该如何应付舞杆...已施展幻术...", fr: "Hermione montrant comment travailler le poteau... Sort d'illusion inclus...", ru: "Гермиона показывает, как работать на шесте... Иллюзорное заклинание включено..." },
    UiString { key: "shop.item.wanted_poster_ITEM.name", en: "Wanted Poster", ar: "بوستر مطلوب", zh: "通缉海报", fr: "Poster Recherché", ru: "Плакат 'Разыскивается'" },
    UiString { key: "shop.item.wanted_poster_ITEM.desc", en: "A Wild West styled Wanted poster depicting our dear headmaster...", ar: "بوستر مطلوب بأسلوب الغرب القديم بيشبه مديرنا العزيز...", zh: "一张狂野西部风格的通缉海报,画着我们亲爱的校长...", fr: "Une affiche de recherche dans le style du Far West représentant notre cher directeur...", ru: "Плакат 'Разыскивается' в стиле Дикого Запада, изображающий нашего дорогого директора..." },
    UiString { key: "shop.item.tonks_poster_ITEM.name", en: "Tonks Poster", ar: "بوستر تونكس", zh: "唐克斯海报", fr: "Poster de Tonks", ru: "Плакат Тонкс" },
    UiString { key: "shop.item.tonks_poster_ITEM.desc", en: "Professor Tonks in her early twenties... Illusion charm included...", ar: "البروفيسور تونكس في أوائل العشرينات... سحر الخداع مشمول...", zh: "桃李年华的唐克斯教授...已施展幻术...", fr: "Professeure Tonks pendant la vingtaine... Sort d'illusion inclus...", ru: "Профессор Тонкс в возрасте чуть за двадцать... Иллюзорное заклинание включено..." },
    UiString { key: "shop.item.naughty_list_ITEM.name", en: "Santa's Naughty List", ar: "قائمة الأشرار عند بابا نويل", zh: "圣诞老人的淘气名单", fr: "Liste des villains enfants du Père Noël", ru: "Список непослушных Санта-Клауса" },
    UiString { key: "shop.item.naughty_list_ITEM.desc", en: "See who was a bad boy, or a bad girl this year!", ar: "شوف مين كان سيء السنة دي، ولد ولا بنت!", zh: "我猜我上你的名单了?", fr: "Voyez qui était un vilain garçon, ou une vilaine fille cette année!", ru: "Посмотрите, кто был плохим мальчиком или плохой девочкой в этом году!" },
    UiString { key: "shop.item.stag_trophy_ITEM.name", en: "Stag Trophy", ar: "كأس الأيل", zh: "雄鹿奖杯", fr: "Trophée de Cerf", ru: "Трофей Оленя" },
    UiString { key: "shop.item.stag_trophy_ITEM.desc", en: "A perfect decoration over your mantelpiece to add a sense of masculinity to the office.", ar: "زينة مثالية فوق المدفأة عشان تدي المكتب إحساس بالرجولة.", zh: "壁炉架上的完美装饰,为办公室增添阳刚之气.", fr: "Une décoration parfaite sur votre cheminée pour ajouter un sentiment de masculinité au bureau.", ru: "Идеальное украшение над вашей каминной полкой, чтобы добавить офису ощущение мужественности." },
    UiString { key: "shop.item.crest_trophy_ITEM.name", en: "Hogwarts Crest", ar: "شعار هوجوورتس", zh: "霍格沃茨冠", fr: "Blason de Poudlard", ru: "Герб Хогвартса" },
    UiString { key: "shop.item.crest_trophy_ITEM.desc", en: "A perfect decoration for the headmaster.", ar: "زينة مثالية لمدير المدرسة.", zh: "校长的完美装饰.", fr: "Une décoration parfaite pour le directeur.", ru: "Идеальное украшение для директора." },
    UiString { key: "shop.item.hat_phoenix_ITEM.name", en: "Phoenix Hat", ar: "قبعة العنقاء", zh: "凤凰帽", fr: "Chapeau Phénix", ru: "Шляпа для Феникса" },
    UiString { key: "shop.item.hat_phoenix_ITEM.desc", en: "A little something to make your pet look less depressing.", ar: "حاجة صغيرة عشان حيوانك الأليف يبان أقل كآبة.", zh: "一点点东西可以让你的宠物看起来不那么令人沮丧.", fr: "Un petit quelque chose pour rendre votre animal de compagnie moins déprimant.", ru: "Маленькая штучка, чтобы ваш питомец выглядел менее удручающе." },
    UiString { key: "shop.item.xmas_phoenix_ITEM.name", en: "Phoenix Christmas Set", ar: "طقم عيد الميلاد للعنقاء", zh: "凤凰圣诞套装", fr: "Ensemble de Noël pour Phénix", ru: "Рождественский набор для Феникса" },
    UiString { key: "shop.item.xmas_phoenix_ITEM.desc", en: "Spreads the Christmas spirit around.", ar: "ينشر روح عيد الميلاد في كل مكان.", zh: "将圣诞精神四处传播.", fr: "Répand l'esprit de Noël.", ru: "Распространяет дух Рождества." },
    UiString { key: "shop.item.halloween_phoenix_ITEM.name", en: "Phoenix Halloween Set", ar: "طقم الهالوين للعنقاء", zh: "凤凰万圣节套装", fr: "Ensemble d'Halloween pour Phénix", ru: "Хэллоуинский набор для Феникса" },
    UiString { key: "shop.item.halloween_phoenix_ITEM.desc", en: "A Halloween themed set for your favourite bird!", ar: "طقم بثيم الهالوين لأحب طيور عندك!", zh: "为您最喜欢的鸟准备的万圣节主题套装!", fr: "Un ensemble d'Halloween pour votre oiseau préféré!", ru: "Хэллоуинский набор для вашей любимой птицы!" },
    UiString { key: "shop.item.hat_owl_ITEM.name", en: "Owl Hat", ar: "قبعة البومة", zh: "猫头鹰的帽子", fr: "Chapeau de hibou", ru: "Шляпа для Совы" },
    UiString { key: "shop.item.hat_owl_ITEM.desc", en: "A hat for an owl. Don't ask, just accept it...", ar: "قبعة لبومة. متسألش، خد بالك بس...", zh: "猫头鹰的帽子. 不要问,接受就好...", fr: "Un chapeau pour un hibou. Ne vous posez pas de questions...", ru: "Шляпа для совы. Не спрашивайте, просто примите это..." },
    UiString { key: "shop.item.xmas_owl_ITEM.name", en: "Owl Christmas Set", ar: "طقم عيد الميلاد للبومة", zh: "猫头鹰圣诞套装", fr: "Ensemble de Noël pour hibou", ru: "Рождественский набор для Совы" },
    UiString { key: "shop.item.xmas_owl_ITEM.desc", en: "Spreads the christmas spirit around.", ar: "ينشر روح عيد الميلاد في كل مكان.", zh: "传播圣诞精神.", fr: "Répand l'esprit de Noël.", ru: "Распространяет дух рождества." },
    UiString { key: "shop.item.hat_fireplace_ITEM.name", en: "Fireplace Hat", ar: "قبعة المدفأة", zh: "壁炉帽", fr: "Chapeau de cheminée", ru: "Шляпа для Камина" },
    UiString { key: "shop.item.hat_fireplace_ITEM.desc", en: "Don't let Johnny get a cold!", ar: "متخلوش جوني يبرد!", zh: "别让强尼感冒了!", fr: "Ne laissez pas Johnny attraper un rhume!", ru: "Не дай Джонни простудиться!" },
    UiString { key: "shop.item.xmas_fireplace_ITEM.name", en: "Fireplace Christmas Set", ar: "طقم عيد الميلاد للمدفأة", zh: "壁炉圣诞套装", fr: "Ensemble de Noël pour cheminée", ru: "Рождественский набор для Камина" },
    UiString { key: "shop.item.xmas_fireplace_ITEM.desc", en: "Spreads the Christmas spirit around.", ar: "ينشر روح عيد الميلاد في كل مكان.", zh: "将圣诞精神四处传播.", fr: "Répand l'esprit de Noël.", ru: "Распространяет дух Рождества." },
    UiString { key: "shop.item.halloween_fireplace_ITEM.name", en: "Fireplace Halloween set #1", ar: "طقم الهالوين للمدفأة #1", zh: "壁炉万圣节装饰#1", fr: "Ensemble d'Halloween pour cheminée #1", ru: "Хэллоуинский набор для камина #1" },
    UiString { key: "shop.item.halloween_fireplace_ITEM.desc", en: "Adds a spooky pumpkin near your fireplace!", ar: "بيضيف قرع مرعب جنب المدفأة!", zh: "在壁炉附近添加一个怪异的南瓜!", fr: "Ajoute une citrouille effrayante près de votre cheminée!", ru: "Добавляет жуткую тыкву возле вашего камина!" },
    UiString { key: "shop.item.halloween_cupboard.name", en: "Cupboard Pumpkin", ar: "قرع الدولاب", zh: "橱柜南瓜", fr: "Citrouille pour armoire", ru: "Тыква для Шкафа" },
    UiString { key: "shop.item.halloween_cupboard.desc", en: "Get in the Halloween spirit with this pumpkin, nobody's eating them so might as well decorate with them!", ar: "ادخل في روح الهالوين بقرع ده، مفيش حد بيكلهم فخليهم زينة!", zh: "用这个南瓜融入万圣节精神,没有人吃它们,所以不妨用它们来装饰!", fr: "Entrez dans l'esprit d'Halloween avec cette citrouille, personne ne les mange donc autant décorer avec!", ru: "Проникнитесь духом Хэллоуина с этой тыквой, их никто не ест, так что можно и украсить!" },
    UiString { key: "shop.item.halloween_rug_ITEM.name", en: "Witch's Rug", ar: "سجادة الساحرة", zh: "女巫的地毯", fr: "Tapis de sorcière", ru: "Ковер Ведьмы" },
    UiString { key: "shop.item.halloween_rug_ITEM.desc", en: "Not to be used for unregulated summoning rituals!", ar: "مش مستخدمة لطقوس استدعاء غير مرخصة!", zh: "不可用于不受管制的召唤仪式!", fr: "Ne pas utiliser pour des rituels d'invocation non réglementés!", ru: "Не использовать для нерегулируемых ритуалов призыва!" },
    UiString { key: "shop.item.halloween_chandelier_ITEM.name", en: "Haunted mansion chandelier", ar: "ثريا القصر المسكون", zh: "鬼屋吊灯", fr: "Lustre de manoir hanté", ru: "Люстра из особняка с привидениями" },
    UiString { key: "shop.item.halloween_chandelier_ITEM.desc", en: "Adds that haunted mansion vibe...", ar: "بيفيضا جو القصر المسكون...", zh: "增添了鬼屋的氛围...", fr: "Ajoute l'ambiance d'un manoir hanté...", ru: "Добавляет атмосферу особняка с привидениями..." },
    UiString { key: "shop.item.halloween_fireplace2_ITEM.name", en: "Jack-Off-Lanterns", ar: "قرع الجاك", zh: "杰克灯笼", fr: "Citrouilles-lanternes", ru: "Дрочи-фонари" },
    UiString { key: "shop.item.halloween_fireplace2_ITEM.desc", en: "Spooky scary pumpkins!", ar: "قرع مرعب ومخيف!", zh: "诡异可怕的南瓜!", fr: "Il va faire tout noir!", ru: "Жуткие страшные тыквы!" },
    UiString { key: "shop.item.halloween_window_monster.name", en: "Halloween Peeper", ar: "متلصص الهالوين", zh: "万圣节窥视者", fr: "Voyeur d'Halloween", ru: "Хэллоуинский Подглядывающий" },
    UiString { key: "shop.item.halloween_window_monster.desc", en: "Adds a friendly little visitor outside your window, I assure you they don't bite... much.", ar: "بيضيف زائر صغير ودود بره شباكك، مضمون إنهم مش بيلدغوا... كتير.", zh: "您的窗外添加一个友好的小访客,我向您保证他们不会咬人...大概吧.", fr: "Ajoute un petit visiteur amical à l'extérieur de votre fenêtre, je vous assure qu'il ne mord pas... Beaucoup.", ru: "Добавляет дружелюбного маленького посетителя за вашим окном, уверяю вас, они не кусаются... сильно." },
    UiString { key: "shop.item.halloween_cupboard_caskets.name", en: "Cupboard Halloween Casket", ar: "تابوت الهالوين للدولاب", zh: "橱柜万圣节棺材", fr: "Cercueil d'Halloween pour armoire", ru: "Хэллоуинский Гроб для Шкафа" },
    UiString { key: "shop.item.halloween_cupboard_caskets.desc", en: "A casket decoration, not even big enough to fit your ego.", ar: "زينة تابوت، مش كبير كفاية يتسع لأناك.", zh: "一个棺材装饰,甚至不足以容纳你的自我.", fr: "Une décoration de cercueil, pas même assez grand pour s'adapter à votre ego.", ru: "Украшение в виде гроба, даже недостаточно большого, чтобы вместить ваше эго." },
    UiString { key: "shop.item.halloween_chair_caskets.name", en: "Chair Halloween Casket", ar: "تابوت الهالوين للكرسي", zh: "椅子万圣节棺材", fr: "Cercueil d'Halloween pour chaise", ru: "Хэллоуинский Гроб для Стула" },
    UiString { key: "shop.item.halloween_chair_caskets.desc", en: "A casket decoration, not even big enough to fit your ego.", ar: "زينة تابوت، مش كبير كفاية يتسع لأناك.", zh: "一个棺材装饰,甚至不足以容纳你的自我.", fr: "Une décoration de cercueil, pas même assez grand pour s'adapter à votre ego.", ru: "Украшение в виде гроба, даже недостаточно большого, чтобы вместить ваше эго." },
    UiString { key: "shop.item.halloween_bat_trophy_ITEM.name", en: "Wall Bats Decorations", ar: "زينة الخفافيش على الحائط", zh: "壁挂蝙蝠装饰品", fr: "Décorations murales de chauves-souris", ru: "Настенные Украшения 'Летучие мыши'" },
    UiString { key: "shop.item.halloween_bat_trophy_ITEM.desc", en: "Decorate your walls with these environmental-friendly paper bat stickers!", ar: "زينا حيطانك بملصقات الخفافيش الورقية الصديقة للبيئة!", zh: "", fr: "Décorez vos murs avec ces autocollants en papier respectueux de l'environnement!", ru: "" },
    UiString { key: "shop.item.halloween_lampL_ITEM.name", en: "Stolen Graveyard Lamp (Left)", ar: "لمبة المقبرة المسروقة (يسار)", zh: "被盗墓地灯（左）", fr: "Lampe tombe volée (Gauche)", ru: "Украденная Лампа с Кладбища (Левая)" },
    UiString { key: "shop.item.halloween_lampL_ITEM.desc", en: "Replace those candles with a spooky looking lamp.", ar: "بدّل الشموع دي بلمبة شكلها مرعب.", zh: "用看起来怪异的灯代替那些蜡烛.", fr: "Remplacez ces bougies par une lampe à l'aspect sinistre.", ru: "Замените эти свечи жутко выглядящей лампой." },
    UiString { key: "shop.item.halloween_lampR_ITEM.name", en: "Stolen Graveyard Lamp (Right)", ar: "لمبة المقبرة المسروقة (يمين)", zh: "被盗墓地灯（右）", fr: "Lampe tombe volée (Gauche)", ru: "Украденная Лампа с Кладбища (Правая)" },
    UiString { key: "shop.item.halloween_lampR_ITEM.desc", en: "Replace those candles with a spooky looking lamp.", ar: "بدّل الشموع دي بلمبة شكلها مرعب.", zh: "用看起来怪异的灯代替那些蜡烛.", fr: "Remplacez ces bougies par une lampe à l'aspect sinistre.", ru: "Замените эти свечи жутко выглядящей лампой." },
    UiString { key: "shop.item.snow_owl_ITEM.name", en: "Snow Owl", ar: "بومة الثلج", zh: "雪鹰", fr: "Hibou des neiges", ru: "Снежная Сова" },
    UiString { key: "shop.item.snow_owl_ITEM.desc", en: "A trusty snow owl that can travel through the worst of storms.", ar: "بومة ثلج موثوقة تقدر تسافر في أسوأ العواصف.", zh: "一只值得信赖的雪鹰,可以穿越最恶劣的风暴.", fr: "Un fidèle hibou des neiges qui peut traverser les pires tempêtes.", ru: "Надежная снежная сова, которая может путешествовать сквозь самые сильные бури." },
    UiString { key: "shop.item.small_owl_ITEM.name", en: "Small Owl", ar: "بومة صغيرة", zh: "小猫头鹰", fr: "Petit hibou", ru: "Маленькая Сова" },
    UiString { key: "shop.item.small_owl_ITEM.desc", en: "A cute little owl to deliver cute little parcels.", ar: "بومة صغيرة لطيفة عشان توصل طرود صغيرة لطيفة.", zh: "送可爱小包裹的可爱小猫头鹰.", fr: "Une hibou tout mignon pour livrer de jolis petits colis.", ru: "Милая маленькая сова для доставки милых маленьких посылок." },
    UiString { key: "shop.item.xmas_lights_ITEM.name", en: "Christmas Lights", ar: "أنوار الكريسماس", zh: "圣诞灯饰", fr: "Lumières de Noël", ru: "Рождественские Огни" },
    UiString { key: "shop.item.xmas_lights_ITEM.desc", en: "A programmable set of LED lights. Remote control batteries not included.", ar: "طقم أنوار LED قابلة للبرمجة. بطاريات الريموت مش متضمنة.", zh: "一组可编程的 LED 灯.不含遥控器电池.", fr: "Un ensemble de lumières LED programmables. Batteries de télécommande non incluses.", ru: "Программируемый набор светодиодных огней. Батарейки для пульта дистанционного управления в комплект не входят." },
    UiString { key: "shop.item.xmas_wreaths_ITEM.name", en: "Christmas Wreaths", ar: "أكاليل الكريسماس", zh: "圣诞花环", fr: "Couronne de Noël", ru: "Рождественские Венки" },
    UiString { key: "shop.item.xmas_wreaths_ITEM.desc", en: "Christmas Wreaths to spread the christmas cheer.", ar: "أكاليل كريسماس تنشر بهجة الكريسماس.", zh: "", fr: "Couronne de Noël pour répandre la joie de Noël.", ru: "" },
    UiString { key: "shop.item.xmas_giftchair_ITEM.name", en: "Christmas Wreaths", ar: "أكاليل الكريسماس", zh: "圣诞花环", fr: "Couronne de Noël", ru: "Рождественские Венки" },
    UiString { key: "shop.item.xmas_giftchair_ITEM.desc", en: "A baby-sized gift-wrapped box. I wonder what's inside?", ar: "علبة هدية بحجم بيبي. يا ترى إيه جواها؟", zh: "一个婴儿大小的礼品包装盒.不知道里面是什么?", fr: "Une paquet cadeau minuscule. Je me demande ce qu'il y a dedans?", ru: "Подарочная коробка размером с младенца. Интересно, что внутри?" },
    UiString { key: "shop.item.xmas_garland_ITEM.name", en: "Christmas Garland", ar: "جارلاند الكريسماس", zh: "圣诞花环", fr: "Guirlande de Noël", ru: "Рождественская Гирлянда" },
    UiString { key: "shop.item.xmas_garland_ITEM.desc", en: "A ever-so-green enchanted garland to get you into christmas spirit!", ar: "جارلاند مسحورة خضرا خالص عشان تدخلك في مزاج الكريسماس!", zh: "一个绿意盎然的魔法花环,让你沉浸在圣诞气氛中!", fr: "Une guirlande enchantée pour vous mettre dans l'esprit de Noël!", ru: "Вечнозеленая заколдованная гирлянда, чтобы погрузить вас в дух Рождества!" },
    UiString { key: "shop.item.xmas_window_santa_ITEM.name", en: "Christmas Window Enchantment", ar: "سحر شباك الكريسماس", zh: "", fr: "", ru: "" },
    UiString { key: "shop.item.xmas_window_santa_ITEM.desc", en: "A window enchantment that will make you think twice before saying \"I don't believe in Santa\" ever again.", ar: "سحر شباك هيخليك تفكر ألف مرة قبل ما تقول \"مش مؤمن بابا نويل\" تاني.", zh: "一扇迷人的窗户,会让你在说出\"我不相信圣诞老人\"之前三思.", fr: "Un enchantement de fenêtre qui vous fera réfléchir à deux fois avant de dire \"Je ne crois pas au père Noël\" à nouveau.", ru: "Зачарование окна, которое заставит вас дважды подумать, прежде чем снова сказать \"Я не верю в Санту\"." },
    UiString { key: "shop.item.lollipop_ITEM.name", en: "Lollipop Candy", ar: "مصاصة", zh: "棒棒糖", fr: "Sucette", ru: "Леденец" },
    UiString { key: "shop.item.lollipop_ITEM.desc", en: "A lollipop candy. An adult candy for kids or kids candy for adults?", ar: "مصاصة. حلوى كبار للأطفال ولا حلوى أطفال للكبار؟", zh: "一个棒棒糖.给孩子的成人糖果或者给成人的儿童糖果?", fr: "Une sucette. Un bonbon d'adulte pour les enfants ou un bonbon d'enfant pour les adultes?", ru: "Леденец. Взрослая конфета для детей или детская конфета для взрослых?" },
    UiString { key: "shop.type.gifts", en: "Gifts", ar: "الهدايا", zh: "礼物", fr: "Cadeaux", ru: "Подарки" },
    UiString { key: "shop.item.chocolate_ITEM.name", en: "Chocolate", ar: "شوكولاتة", zh: "巧克力", fr: "Chocolat", ru: "Шоколад" },
    UiString { key: "shop.item.chocolate_ITEM.desc", en: "The recipe for this delicious milk chocolate is kept a secret. (Rumoured to contain dried faeries).", ar: "وصفة الشوكولاتة باللبن اللذيذة دي متسابة سر. (بيقولوا إنها فيها جنيات مجففة).", zh: "这种美味牛奶巧克力的配方是保密的. (传说里面有风干的仙子).", fr: "La recette de ce délicieux chocolat au lait est gardée secrète. (Une rumeur circule selon laquelle il contiendrait des fées séchées).", ru: "Рецепт этого вкусного молочного шоколада держится в секрете. (По слухам, содержит сушеных фей)." },
    UiString { key: "shop.item.plush_owl_ITEM.name", en: "Plush owl", ar: "بومة قماش", zh: "毛绒猫头鹰", fr: "Peluche hibou", ru: "Плюшевая сова" },
    UiString { key: "shop.item.plush_owl_ITEM.desc", en: "A Toy owl stuffed with feathers of an actual owl. It's so cuddly!", ar: "بومة لعبة محشية بريش بومة حقيقية. دي حضنية أوي!", zh: "填充有猫头鹰羽毛的玩具猫头鹰.太可爱了!", fr: "Un hibou en peluche rembourré avec des plumes de hibou. Il est si doux!", ru: "Игрушечная сова, набитая перьями настоящей совы. Она такая приятная на ощупь!" },
    UiString { key: "shop.item.butterbeer_ITEM.name", en: "Butterbeer", ar: "بتربير", zh: "黄油啤酒", fr: "Bière au Beurre", ru: "Сливочное пиво" },
    UiString { key: "shop.item.butterbeer_ITEM.desc", en: "Girls can't resist this beverage's buttery texture. Therefore it's always in high demand among the boys.", ar: "البنات مش بيقاوموا قوام الزبدة بتاع المشروب ده. عشان كده دايمًا مطلوب جدًا عند الولاد.", zh: "女孩无法抗拒这种饮料的黄油质地.因此,它在男孩中总是有很高的需求.", fr: "Les filles ne peuvent pas résister à la texture beurrée de cette boisson. C'est pourquoi elle est toujours très demandée par les garçons..", ru: "Девушки не могут устоять перед сливочной текстурой этого напитка. Поэтому он всегда пользуется большим спросом среди мальчиков." },
    UiString { key: "shop.item.science_mag_ITEM.name", en: "Educational Magazines", ar: "مجلات تعليمية", zh: "教育杂志", fr: "Magazines éducatifs", ru: "Образовательные журналы" },
    UiString { key: "shop.item.science_mag_ITEM.desc", en: "Educational magazines.\nthe Trusty companions of every social outcast.", ar: "مجلات تعليمية.\nرفيقك الموثوق لكل منبوذ اجتماعيًا.", zh: "教育杂志.\n每个社会弃儿的可靠伙伴.", fr: "Des magazines éducatifs.\nLe fidèle Compagnon de tout paria de la société.", ru: "Образовательные журналы.\nНадежные спутники каждого социального изгоя." },
    UiString { key: "shop.item.girls_mag_ITEM.name", en: "Girly Magazines", ar: "مجلات بنات", zh: "少女杂志", fr: "Magazines féminins", ru: "Журналы для девочек" },
    UiString { key: "shop.item.girls_mag_ITEM.desc", en: "Girly magazines.\nAll cool girls are reading these.", ar: "مجلات بنات.\nكل البنات الشيك بيقروا دي.", zh: "少女杂志.\n所有酷女孩都在读这些.", fr: "Des magazines féminins.\nToutes les filles cool lisent ces trucs.", ru: "Журналы для девочек.\nВсе крутые девочки их читают." },
    UiString { key: "shop.item.adult_mag_ITEM.name", en: "Adult magazines", ar: "مجلات للكبار", zh: "成人杂志", fr: "Magazines pour adultes", ru: "Журналы для взрослых" },
    UiString { key: "shop.item.adult_mag_ITEM.desc", en: "Your boyfriend is turning into a nice guy?\nYour husband won't abuse you any more?\nAll you wanted to know about relationships, love and sex. Mostly about sex.", ar: "صاحبك بيتحول لراجل كويس؟\nجوزك مش هيأذيكي تاني؟\nكل اللي عايزة تعرفيه عن العلاقات والحب والجنس. غالباً عن الجنس.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.item.porn_mag_ITEM.name", en: "Porn magazines", ar: "مجلات إباحية", zh: "色情杂志", fr: "Magazines pornographiques", ru: "Порно журналы" },
    UiString { key: "shop.item.porn_mag_ITEM.desc", en: "Give these to your girlfriend to test her, to your wife to shame her and to your daughter to avoid \"the talk\".", ar: "اديهم لحبيبتك عشان تختبرها، لمراتك عشان تخجلها، ولبنتك عشان تتجنب \"الكلام\".", zh: "把这些给你的女朋友测试她,给你的妻子羞辱她,给你的女儿避免\"登dua郎的谈话\".", fr: "Donnez-les à votre petite amie pour la tester, à votre femme pour lui donner honte et à votre fille pour éviter \"la discussion\".", ru: "Дайте их своей девушке, чтобы проверить ее, своей жене, чтобы пристыдить ее, и своей дочери, чтобы избежать \"разговора\"." },
    UiString { key: "shop.item.krum_poster_ITEM.name", en: "Viktor Krum Poster", ar: "بوستر فيكتور كروم", zh: "维克托 克鲁姆海报", fr: "Poster de Viktor Krum", ru: "Плакат Виктора Крама" },
    UiString { key: "shop.item.krum_poster_ITEM.desc", en: "A skilled Quidditch Seeker, Viktor has been selected to play for the Bulgarian National Quidditch team despite still going to school, and is widely regarded as one of the best players in the world.", ar: "فيكتور باحث كويدتش ماهر، اتختار يلعب لمنتخب بلغاريا الوطني للكويدتش رغم إنه لسه بيدرس، ومعروف على نطاق واسع إنه من أحسن اللاعبين في العالم.", zh: "维克托是一名技术娴熟的魁地奇找球手,尽管仍在上学,但他仍被选中为保加利亚国家魁地奇球队效力,并被大众认可是世界上最好的球员之一.", fr: "Un poursuiveur de Quidditch qualifié, Viktor a été sélectionné pour jouer pour l'équipe nationale Bulgare de Quidditch, bien qu'il soit encore à l'école, et est largement considéré comme l'un des meilleurs joueurs au monde.", ru: "Искусный ловец в Квиддиче, Виктор был выбран для игры за сборную Болгарии по Квиддичу, несмотря на то, что все еще учится в школе, и широко считается одним из лучших игроков в мире." },
    UiString { key: "shop.item.sexy_lingerie_ITEM.name", en: "Sexy Lingerie", ar: "لانجيري مثيرة", zh: "性感内衣", fr: "Lingerie sexy", ru: "Сексуальное белье" },
    UiString { key: "shop.item.sexy_lingerie_ITEM.desc", en: "Sexy lingerie \"Fairy Godmother\". Charm your wizard in bed or impress your sisters at a Sabbath.", ar: "لانجيري مثيرة \"الجنية الأم\". اسحري ساحرك في السرير أو ابهري أخواتك في السابات.", zh: "", fr: "Lingerie sexy \"Marraine la bonne fée\". Charmez votre magicien au lit ou impressionnez vos sœurs le jour du sabbat.", ru: "" },
    UiString { key: "shop.item.sexy_stockings_ITEM.name", en: "Sexy Stockings", ar: "ستوكينجات مثيرة", zh: "性感丝袜", fr: "Collants sexy", ru: "Сексуальные чулки" },
    UiString { key: "shop.item.sexy_stockings_ITEM.desc", en: "Somewhere between now and the dark-ages came the invention of stockings, when you want to show some skin but not too much.", ar: "في وقت ما بين دلوقتي والعصور المظلمة اخترعوا الستوكينجات، لما تحبي توري شوية جلد بس مش كتير.", zh: "从现在到黑暗时代之间的某个地方出现了长袜的发明,当你想展示一些皮肤但又不想太多时.", fr: "Quelque part entre maintenant et l'ancien temps est née l'invention des collants, quand vous voulez montrer un peu de peau mais pas trop.", ru: "Где-то между настоящим временем и темными веками были изобретены чулки, когда вы хотите показать немного кожи, но не слишком много." },
    UiString { key: "shop.item.pink_condoms_ITEM.name", en: "A Pack Of Condoms", ar: "علبة كوندومات", zh: "一包避孕套", fr: "Un paquet de préservatifs", ru: "Пачка презервативов" },
    UiString { key: "shop.item.pink_condoms_ITEM.desc", en: "Unleash the one-horned beast!\n{size=-4}May contain traces of actual unicorn saliva.{/size}", ar: "أطلق الوحش وحيد القرن!\n{size=-4}ممكن يحتوي على آثار لعاب يونيكورن حقيقي.{/size}", zh: "粉色独角兽避孕套!\n{size=-4}释放独角兽!可能含有实际独角兽唾液的痕迹.{/size}", fr: "Libérez la bête à une corne!\n{size=-4}Peut contenir des traces de salive d'une vraie licorne.{/size}", ru: "Выпустите однорогого зверя!\n{size=-4}Может содержать следы настоящей слюны единорога.{/size}" },
    UiString { key: "shop.item.vibrator_ITEM.name", en: "Vibrator", ar: "فيبريتور", zh: "振动棒", fr: "Vibromasseur", ru: "Вибратор" },
    UiString { key: "shop.item.vibrator_ITEM.desc", en: "A magnificent, magically enhanced vibrator made of vine wood, with a dragon heartstring core.", ar: "فيبريتور فخم معزز سحريًا مصنوع من خشب الكرم، بنواة من أوتار قلب التنين.", zh: "一个由藤木制成的宏伟的魔法增强振动器,带有龙心弦核心.", fr: "Un magnifique vibromasseur en bois de vigne magiquement amélioré, avec un cœur en corde de dragon.", ru: "Великолепный, магически усиленный вибратор из виноградной лозы, с сердцевиной из сердечной жилы дракона." },
    UiString { key: "shop.item.anal_lube_ITEM.name", en: "Jar of lubricant", ar: "برطمان مزلّق", zh: "一罐润滑剂", fr: "Pot de lubrifiant", ru: "Банка смазки" },
    UiString { key: "shop.item.anal_lube_ITEM.desc", en: "A Jar full of lube, Buy this for your loved one - show that you care.", ar: "برطمان مليان مزلّق، اشتره لشريك حياتك - عرّفه إنك بتفكر فيه.", zh: "一个装满润滑油的罐子,为您所爱的人买这个 - 表明您在乎.", fr: "Un pot plein de lubrifiant, achetez-le pour votre partenaire - montrez que vous pensez profondément à eux.", ru: "Банка, полная смазки. Купите это для своей любимой - покажите, что вам не все равно." },
    UiString { key: "shop.item.ballgag_and_cuffs_ITEM.name", en: "Ball gag and cuffs", ar: "كرة فم وقيد", zh: "口球和手铐", fr: "Bâillon et menottes", ru: "Шариковый кляп и наручники" },
    UiString { key: "shop.item.ballgag_and_cuffs_ITEM.desc", en: "Ball gag and cuffs, Turn your soulmate into your cellmate.", ar: "كرة فم وقيد، حوّل شريك روحك لرفيق زنزانتك.", zh: "口球和手铐,把你的灵魂伴侣变成你的狱友.", fr: "Bâillon et menottes, transformez votre compagnon en votre compagnon de cellule.", ru: "Шариковый кляп и наручники. Превратите свою вторую половинку в сокамерницу." },
    UiString { key: "shop.item.anal_plugs_ITEM.name", en: "Anal plugs", ar: "سدادات شرجية", zh: "肛门塞", fr: "Plugs anaux", ru: "Анальные пробки" },
    UiString { key: "shop.item.anal_plugs_ITEM.desc", en: "Anal plugs decorated with actual tails. Sizes vary to satisfy expert practitioners and beginner alike.", ar: "سدادات شرجية متزينة بديول حقيقية. الأحجام متنوعة عشان ترضي المحترفين والمبتدئين.", zh: "用实际尾巴装饰的肛塞.尺寸各不相同,以满足专家从业者和初学者的一致好评.", fr: "Plugs anaux décorés de vraies queues. Les tailles varient pour satisfaire aussi bien les utilisateur expérimentés que les débutants.", ru: "Анальные пробки, украшенные настоящими хвостами. Размеры варьируются, чтобы удовлетворить как опытных практиков, так и новичков." },
    UiString { key: "shop.item.testral_strapon_ITEM.name", en: "Thestral Strap-on", ar: "ستراب-أون ثيسترال", zh: "夜骐束带", fr: "Gode-ceinture Sombral", ru: "Страпон-Фестрал" },
    UiString { key: "shop.item.testral_strapon_ITEM.desc", en: "Thestral strap-on.\nWhen you see it, you'll shit bricks.", ar: "ستراب-أون ثيسترال.\nلما تشوفه هتخبط.", zh: "夜骐束带.\n当你看到它的时候,你会情绪失常.", fr: "Un gode-ceinture Sombral.\nVous allez avoir les fesses qui font bravo en le voyant.", ru: "Страпон-Фестрал.\nКогда увидишь, окирпичишься." },
    UiString { key: "shop.item.broom_2000_ITEM.name", en: "Lady Speed Stick-2000", ar: "ليدي سبيد ستك-2000", zh: "女巫速度棒-2000", fr: "Nymphox-2000", ru: "Леди Спид Стик-2000" },
    UiString { key: "shop.item.broom_2000_ITEM.desc", en: "{size=-2}The \"Lady Speed Stick-2000\", an elegant way of transportation for passionate witches. The trademarked saddle guarantees full satisfaction. Get one for your witch and she won't use her boring old broom ever again!{/size}", ar: "{size=-2}\"ليدي سبيد ستك-2000\"، طريقة نقل أنيقة للساحرات الشغوفات. السرج المسجّل يضمن إشباع كامل. خد واحدة لساحرتك وهتسيب مكنستها القديمة المملة للأبد!{/size}", zh: "{size=-2}\"女巫速度棒-2000\",热情女巫的优雅交通方式.标志性马鞍保证完全满意.给你的女巫买一把,她再也不会用她那无聊的旧扫帚了!{/size}", fr: "{size=-2}Le \"Nymphox-2000\", un moyen de transport élégant pour les sorcières passionnées. La selle de marque garantit une pleine satisfaction. Achetez-en un pour votre sorcière et elle n'utilisera plus son vieux balai ennuyeux!{/size}", ru: "{size=-2}\"Леди Спид Стик-2000\", элегантный способ передвижения для страстных ведьм. Запатентованное седло гарантирует полное удовлетворение. Купите один для своей ведьмы, и она больше никогда не будет использовать свою скучную старую метлу!{/size}" },
    UiString { key: "shop.item.sexdoll_ITEM.name", en: "Sex doll \"Joanne\"", ar: "دمية جنس \"جوان\"", zh: "性玩偶\"乔安妮\"", fr: "Poupée sexuelle \"Candice\"", ru: "Секс-кукла \"Джоанна\"" },
    UiString { key: "shop.item.sexdoll_ITEM.desc", en: "It's so realistic. Almost looks like a real human under the influence of a spell of some sort.", ar: "واقعية جدًا. شبه إنسان حقيقي تحت تأثير سحر من نوع ما.", zh: "这太真实了.在某种咒语的影响下几乎看起来像一个真正的人类.", fr: "C'est tellement réaliste. On dirait presque un humain sous l'influence d'une sorte de sort.", ru: "Она такая реалистичная. Почти выглядит как настоящий человек под влиянием какого-то заклинания." },
    UiString { key: "shop.item.anal_beads_ITEM.name", en: "Anal beads", ar: "خرز شرجي", zh: "肛门拉珠", fr: "Perles anales", ru: "Анальные бусы" },
    UiString { key: "shop.item.anal_beads_ITEM.desc", en: "Anal beads engraved with a strange inscription \"Property of L.C.\".", ar: "خرز شرجي محفور عليه كتابة غريبة \"ملك ل.س.\".", zh: "肛门拉珠上刻着奇怪的铭文\"L.C.的私人财产\".", fr: "Perles anales gravées d'une étrange inscription \"Propriété de L.C.\".", ru: "Анальные бусы с выгравированной странной надписью \"Собственность Л.К.\"." },
    UiString { key: "shop.item.wine_ITEM.name", en: "Wine", ar: "نبيذ", zh: "葡萄酒", fr: "Vin", ru: "Вино" },
    UiString { key: "shop.item.wine_ITEM.desc", en: "For the more refined palate.", ar: "للذوق الأرقى.", zh: "更精致的口感.", fr: "Pour le palais plus raffiné.", ru: "Для более изысканного вкуса." },
    UiString { key: "shop.item.firewhisky_ITEM.name", en: "Firewhisky", ar: "فيرويسكي", zh: "火焰威士忌", fr: "Whisky Pur Feu", ru: "Огненный виски" },
    UiString { key: "shop.item.firewhisky_ITEM.desc", en: "Great taste with a fiery burn.", ar: "طعم رائع مع حرق ناري.", zh: "味道很好,喝起来很烧.", fr: "Grand goût avec un après goût flamboyant.", ru: "Отличный вкус с огненным жжением." },
    UiString { key: "shop.item.bat_spleen_ITEM.name", en: "Bat Spleen", ar: "طحال خفاش", zh: "蝙蝠脾脏", fr: "Rate de chauve-souris", ru: "Селезенка летучей мыши" },
    UiString { key: "shop.item.bat_spleen_ITEM.desc", en: "It has a beautiful pink colour and a nasty smell.", ar: "لونه وردي جميل وريحته كريهة.", zh: "它有美丽的粉红色和难闻的气味.", fr: "Elle a une belle couleur rose et une odeur désagréable.", ru: "У нее красивый розовый цвет и неприятный запах." },
    UiString { key: "shop.type.ingredients", en: "Ingredients", ar: "مكونات", zh: "材料", fr: "Ingrédients", ru: "Ингредиенты" },
    UiString { key: "shop.item.hair_animal_ITEM.name", en: "Animal Hair", ar: "شعر حيوان", zh: "动物毛发", fr: "Poils d'animal", ru: "Шерсть животного" },
    UiString { key: "shop.item.hair_animal_ITEM.desc", en: "A bunch of animal hair of unknown origin.", ar: "حزمة شعر حيوان من مصدر مجهول.", zh: "一束来历不明的动物毛发.", fr: "Un touffe de poils d'un animal d'origine inconnue.", ru: "Клок шерсти животного неизвестного происхождения." },
    UiString { key: "shop.item.dried_nettle_ITEM.name", en: "Dried Nettle", ar: "قراص مجفف", zh: "干荨麻", fr: "Ortie séchée", ru: "Сушеная крапива" },
    UiString { key: "shop.item.dried_nettle_ITEM.desc", en: "Not so stingy in its current form.", ar: "مش لسه لسه في شكله الحالي.", zh: "目前看来其实也没多干.", fr: "Pas si irritant dans sa forme actuelle.", ru: "Не такая жгучая в своей нынешней форме." },
    UiString { key: "shop.item.bicorn_horn_ITEM.name", en: "Bicorn Horn", ar: "قرن بيكورن", zh: "双角兽角", fr: "Corne de Bicorne", ru: "Рог двурога" },
    UiString { key: "shop.item.bicorn_horn_ITEM.desc", en: "One of the horns that belonged to a bi-horned bicorn.", ar: "واحد من القرون اللي كانت لبيكورن ذي قرنين.", zh: "属于双角兽的两支角之一.", fr: "Une des cornes qui appartenait à un Bicorne bi-corné.", ru: "Один из рогов, принадлежавших двурогому двурогу." },
    UiString { key: "shop.item.fluxweed_ITEM.name", en: "Fluxweed", ar: "عشبة الفلاكسويد", zh: "流液草", fr: "Sisymbre", ru: "Горечавка" },
    UiString { key: "shop.item.fluxweed_ITEM.desc", en: "Can make a good substitute for mustard.", ar: "ممكن تكون بديل كويس عن الخردل.", zh: "可以很好地代替芥末.", fr: "Peut être un bon substitut à la moutarde.", ru: "Может стать хорошей заменой горчице." },
    UiString { key: "shop.item.knotgrass_ITEM.name", en: "Knotgrass", ar: "عشبة العقدة", zh: "两耳草", fr: "Polygonum", ru: "Горец птичий" },
    UiString { key: "shop.item.knotgrass_ITEM.desc", en: "Often used in distillery of alcohol.", ar: "بتتستخدم كتير في تقطير الكحول.", zh: "常用于酿酒厂.", fr: "Souvent utilisé dans la fabrication d'alcool.", ru: "Часто используется при дистилляции алкоголя." },
    UiString { key: "shop.item.leeches_ITEM.name", en: "Leeches", ar: "ذباب ماص", zh: "蚂蟥", fr: "Sangsues", ru: "Пиявки" },
    UiString { key: "shop.item.leeches_ITEM.desc", en: "A jar full of little blood suckers.", ar: "برطمان مليان علق صغير.", zh: "一个装满小吸血鬼蚂蟥的罐子.", fr: "Un pot plein de petits suceurs de sang.", ru: "Банка, полная маленьких кровопийц." },
    UiString { key: "shop.item.pufferfish_eyes_ITEM.name", en: "Pufferfish Eyes", ar: "عيون سمكة النفخ", zh: "河豚的眼睛", fr: "Yeux de poisson-globe", ru: "Глаза рыбы-фугу" },
    UiString { key: "shop.item.pufferfish_eyes_ITEM.desc", en: "Description says that the fish were fed with carrot.", ar: "الوصف بيقول إن السمك كان بيتطعم بالجزر.", zh: "据说这条鱼是用胡萝卜喂食的.", fr: "La description indique que le poisson a été nourri avec une carotte.", ru: "В описании сказано, что рыб кормили морковью." },
    UiString { key: "shop.item.hair_luna_ITEM.name", en: "Luna's Hair", ar: "شعر لونا", zh: "卢娜的头发", fr: "Cheveux de Luna", ru: "Волос Полумны" },
    UiString { key: "shop.item.hair_luna_ITEM.desc", en: "A lock of Luna Lovegood's hair.", ar: "خصلة من شعر لونا لوفجود.", zh: "卢娜 洛夫古德的头发.", fr: "Une mèche de cheveux de Luna Lovegood.", ru: "Локон волос Полумны Лавгуд." },
    UiString { key: "shop.item.hair_hermione_ITEM.name", en: "Hermione's Hair", ar: "شعر هيرميون", zh: "赫敏的头发", fr: "Cheveux d'Hermione", ru: "Волос Гермионы" },
    UiString { key: "shop.item.hair_hermione_ITEM.desc", en: "A lock of Hermione Granger's hair.", ar: "شعرة من شعر هيرميون جرانجر.", zh: "赫敏 格兰杰的头发.", fr: "Une mèche de cheveux d'Hermione Granger.", ru: "Локон волос Гермионы Грейнджер." },
    UiString { key: "shop.item.breast_potion_ITEM.name", en: "Breast Expansion", ar: "تكبير البزاز", zh: "丰胸药水", fr: "Augmentation mammaire", ru: "Увеличение груди" },
    UiString { key: "shop.item.breast_potion_ITEM.desc", en: "Enlarges the chest of the consumer. \nDisclaimer: May cause nipple sensitivity.", ar: "بيكبر صدر اللي بيشربها.\nتحذير: ممكن يسبب حساسية في الحلمات.", zh: "让使用者的胸部变大.\n免责声明：可能使乳头变得敏感.", fr: "Élargis la poitrine du consommateur. \nAvertissement: Peut causer une sensibilité des tétons.", ru: "Увеличивает грудь потребителя. \nОтказ от ответственности: Может вызвать чувствительность сосков." },
    UiString { key: "shop.type.potions", en: "Potions", ar: "جرعات", zh: "药水", fr: "Potions", ru: "Зелья" },
    UiString { key: "shop.item.ass_potion_ITEM.name", en: "Ass Expansion", ar: "تكبير الطيز", zh: "丰臀药水", fr: "Augmentation postérieure", ru: "Увеличение задницы" },
    UiString { key: "shop.item.ass_potion_ITEM.desc", en: "Enlarges the buttocks of the consumer.", ar: "يكبّر مؤخرية المستهلك.", zh: "让使用者的屁股变大.", fr: "Élargis les fesses du consommateur.", ru: "Увеличивает ягодицы потребителя." },
    UiString { key: "shop.item.cat_potion_ITEM.name", en: "Cat Potion", ar: "شراب القط", zh: "猫转化药剂", fr: "Potion de Chat", ru: "Кошачье зелье" },
    UiString { key: "shop.item.cat_potion_ITEM.desc", en: "Turns the consumer into another person. \nDisclaimer: Polyjuice potions may only contain human ingredients or unknown effects may occur.", ar: "يحوّل المستهلك لشخص تاني. \nتنبيه: شراب البولي جوس لازم يحتوي على مكونات بشرية بس، وإلا ممكن تحصل تأثيرات مجهولة.", zh: "让使用者变成另一种生物.\n免责声明：该复方药剂药水可能只不能含有人体成分,否则可能会产生未知效果.", fr: "Transforme le consommateur en une autre personne. \nAvertissement: Les potions de Polynectar ne peuvent contenir que des ingrédients humains ou des effets inconnus peuvent se produire.", ru: "Превращает потребителя в другого человека. \nОтказ от ответственности: Оборотные зелья могут содержать только человеческие ингредиенты, иначе могут возникнуть неизвестные эффекты." },
    UiString { key: "shop.item.luna_potion_ITEM.name", en: "Luna Potion", ar: "شراب لونا", zh: "卢娜转换药剂", fr: "Potion de Luna", ru: "Зелье Полумны" },
    UiString { key: "shop.item.luna_potion_ITEM.desc", en: "Turns the consumer into another person. \nThis potion requires a strand of Luna's hair.", ar: "يحوّل المستهلك لشخص تاني. \nده الشراب محتاج شعرة من شعر لونا.", zh: "将使用者变成另一个人.\n这种药剂需要卢娜的一缕头发.", fr: "Transforme le consommateur en une autre personne. \nCette potion nécessite une mèche de cheveux de Luna.", ru: "Превращает потребителя в другого человека. \nЭто зелье требует прядь волос Полумны." },
    UiString { key: "shop.item.puzzle_box_ITEM.name", en: "Puzzle Box", ar: "صندوق الأحجية", zh: "拼图盒", fr: "Boite de puzzle", ru: "Коробка-головоломка" },
    UiString { key: "shop.item.puzzle_box_ITEM.desc", en: "A wooden box with a slide puzzle located on top of it. It was found hidden behind one of the loose bricks in the fireplace. Who knows what's inside.", ar: "صندوق خشبي فيه أحجية انزلاقية على فوقه. اتلاقي مخبي ورا واحدة من الطوب المتحرك في المدفأة. مين يعرف إيه اللي جواه.", zh: "一个木箱,上面有一个滑动拼图.它被发现藏在壁炉里一块松动的砖后面.谁知道里面是什么.", fr: "Une boîte en bois avec un puzzle à glissière situé sur le dessus. Il a été trouvé caché derrière une brique mal fixée dans la cheminée. Qui sait ce qu'il y a à l'intérieur.", ru: "Деревянная коробка с пазлом-пятнашкой на крышке. Она была найдена спрятанной за одним из шатающихся кирпичей в камине. Кто знает, что внутри." },
    UiString { key: "shop.type.quest_items", en: "Quest Items", ar: "أغراض المهمة", zh: "任务物品", fr: "Objets de quête", ru: "Квестовые предметы" },
    UiString { key: "shop.item.collar_ITEM.name", en: "Magic Collar", ar: "طوق سحري", zh: "魔法项圈", fr: "Collier magique", ru: "Волшебный ошейник" },
    UiString { key: "shop.item.collar_ITEM.desc", en: "{size=-2}A collar made out of metal. It has an inscription on the back.\n\n{/size}{size=-2}{i}\"Transforms to show the wearers true self.\n WARNING: May cause harm to adjacent clothing during transformation.\"{/i}{/size}", ar: "{size=-2}طوق مصنوع من المعدن. فيه نقش على ظهره.\n\n{/size}{size=-2}{i}\"يتحول عشان يوري الحقيقة اللي ورا اللي بيلبسه.\n تحذير: ممكن يسبب ضرر للملابس المجاورة أثناء التحول.\"{/i}{/size}", zh: "{size=-2}金属做的项圈.背面有铭文.\n\n{/size}{size=-2}{i}\"用以释放佩戴者的真实自我.\n 警告：在转换过程中可能会对衣物造成伤害.\"{/i}{/size}", fr: "{size=-2}Un collier en métal. Il a une inscription sur le dos.\n\n{/size}{size=-2}{i}\"Se transforme pour montrer la vraie nature du porteur.\n ATTENTION: Peut nuire aux vêtements adjacents pendant la transformation.\"{/i}{/size}", ru: "{size=-2}Ошейник из металла. На обратной стороне есть надпись.\n\n{/size}{size=-2}{i}\"Трансформируется, чтобы показать истинную сущность носителя.\n ВНИМАНИЕ: Может повредить прилегающую одежду во время трансформации.\"{/i}{/size}" },
    UiString { key: "shop.item.buttplugs_ITEM.name", en: "Set of Butt Plugs", ar: "طقم سدادات طيز", zh: "一套肛塞", fr: "Ensemble de plugs anaux", ru: "Набор анальных пробок" },
    UiString { key: "shop.item.buttplugs_ITEM.desc", en: "An assortment of butt plugs in various themes and sizes.", ar: "تشكيلة سدادات طيز بأشكال وأحجام مختلفة.", zh: "各种主题和尺寸的肛塞.", fr: "Un assortiment de plugs de différents style et tailles.", ru: "Ассортимент анальных пробок различной тематики и размеров." },
    UiString { key: "shop.item.lootbox_ITEM.name", en: "Pack of Cards", ar: "حزمة كروت", zh: "一包巫师牌", fr: "Paquet de cartes", ru: "Колода карт" },
    UiString { key: "shop.item.lootbox_ITEM.desc", en: "A pack of wizard cards. You won't know what's inside until you open it.", ar: "حزمة كروت سحرة. مش هتعرف إيه اللي جواها لحد ما تفتحها.", zh: "一包巫师牌.除非你打开它,否则你不知道里面是什么.", fr: "Un paquet de cartes Wizard. Vous ne saurez pas ce qu'il y a à l'intérieur avant que vous l'ouvriez.", ru: "Колода карт волшебников. Вы не узнаете, что внутри, пока не откроете." },
    UiString { key: "shop.item.sealed_scroll_ITEM.name", en: "Sealed Scroll", ar: "مخطوطة مختومة", zh: "密封的卷轴", fr: "Parchemin scellé", ru: "Запечатанный свиток" },
    UiString { key: "shop.item.sealed_scroll_ITEM.desc", en: "The scroll can be used to transmute one-self into.. something.\n{size=-4}Hint: The user can't be a virgin.{/size}", ar: "المخطوطة ممكن تتستخدم عشان تتحول لـ.. حاجة.\n{size=-4}تلميح: المستخدم لازم يكون مش عذراء.{/size}", zh: "卷轴可以用来将一个人转变成...某种东西.\n{size=-4}提示：用户不能是处子.{/size}", fr: "Le rouleau peut être utilisé pour se transmuter en.. Quelque chose.\n{size=-4}Indice: L'utilisateur ne peut pas être vierge.{/size}", ru: "Свиток можно использовать для превращения себя в... нечто.\n{size=-4}Подсказка: Пользователь не может быть девственником.{/size}" },
    UiString { key: "shop.item.quidditchguide_ITEM.name", en: "Quidditch Guide", ar: "دليل الكويدتش", zh: "魁地奇指南", fr: "Guide de Quidditch", ru: "Руководство по Квиддичу" },
    UiString { key: "shop.item.quidditchguide_ITEM.desc", en: "This book contains the basic knowledge of Quidditch.", ar: "الكتاب ده فيه المعلومات الأساسية عن الكويدتش.", zh: "这本书包含魁地奇的基本知识.", fr: "Ce livre contient les connaissances de base du Quidditch.", ru: "Эта книга содержит базовые знания о Квиддиче." },
    UiString { key: "shop.item.thequibbler_ITEM.name", en: "The Quibbler #NO. 24027", ar: "الكوبلر #رقم 24027", zh: "唱唱反调#24027期", fr: "Le Chicaneur #Num. 24027", ru: "Придира #НОМЕР 24027" },
    UiString { key: "shop.item.thequibbler_ITEM.desc", en: "This tabloid includes conspiracy theories and discussions of imaginary creatures and other weirdness.", ar: "الصحيفة دي فيها نظريات مؤامرة ونقاشات عن مخلوقات خيالية وحاجات غريبة تانية.", zh: "这家小报包括阴谋论以及对虚构生物和其他怪异事物的讨论.", fr: "Ce tabloïd comprend des théories du complot et des discussions sur des créatures imaginaires et autres bizarreries.", ru: "Этот таблоид включает теории заговора и обсуждения воображаемых существ и прочих странностей." },
    UiString { key: "shop.item.experimental_recipes_ITEM.name", en: "Experimental Potion Recipes", ar: "وصفات شرابات تجريبية", zh: "实验药剂配方", fr: "Recettes de potions expérimentales", ru: "Рецепты экспериментальных зелий" },
    UiString { key: "shop.item.experimental_recipes_ITEM.desc", en: "This piece of paper has Snape's handwriting all over it.", ar: "الورقة دي فيها خط سناب في كل حتة.", zh: "这张纸上全是斯内普的笔迹.", fr: "Ce morceau de papier est rempli de l'écriture de Rogue.", ru: "Этот лист бумаги весь исписан почерком Снегга." },
    UiString { key: "shop.item.vibrators_ITEM.name", en: "Box o' fun", ar: "صندوق المرح", zh: "欢乐盒", fr: "Boîte d'fun", ru: "Коробка веселья" },
    UiString { key: "shop.item.vibrators_ITEM.desc", en: "A box full of vibrating devices in different shapes and forms. Some of them remain turned on.", ar: "صندوق مليان أجهزة اهتزازية بأشكال وأنواع مختلفة. بعض لسه شغالة.", zh: "一盒装满了形状各异振动装置的盒子.其中一些仍处于开启状态.", fr: "Une boîte remplie de dispositifs vibrants de formes différentes. Certains d'entre eux restent allumés.", ru: "Коробка, полная вибрирующих устройств разных форм и видов. Некоторые из них остаются включенными." },
    UiString { key: "shop.item.poker_outfit_ITEM.name", en: "Poke-her-nips Outfit", ar: "ملابس دق الحلمتين", zh: "性感荷官", fr: "Tenue de Brêlantte", ru: "Наряд 'Ткни-в-соски'" },
    UiString { key: "shop.item.poker_outfit_ITEM.desc", en: "An outfit that doesn't leave much for the mind's desire, perfect for a lewd card loving girl.", ar: "زي مبيسيبش مجال للخيال، مثالي لبنت بتحب الكروت الفاضحة.", zh: "一套没有留下太多的想象空间,完美且下流淫荡的服装.", fr: "Une tenue qui ne laisse pas beaucoup de place à l'imagination, parfaite pour une fille obscène aimant les cartes.", ru: "Наряд, который мало что оставляет для воображения, идеально подходит для девушки, любящей пошлые карты." },
    UiString { key: "shop.item.ball_outfit_ITEM.name", en: "Classy Ball Dress", ar: "فستان حفلة راقٍ", zh: "舞会礼服", fr: "Robe de bal chic", ru: "Элегантное Бальное Платье" },
    UiString { key: "shop.item.ball_outfit_ITEM.desc", en: "A fancy dress for a fancy witch.", ar: "فستان فخم لساحرة فخمة.", zh: "给女巫穿的奇装异服.", fr: "Une robe chic pour une sorcière chic.", ru: "Шикарное платье для шикарной ведьмы." },
    UiString { key: "shop.item.maid_outfit_ITEM.name", en: "French Maid Costume", ar: "زي خادمة فرنسية", zh: "法国女仆装", fr: "Costume de Femme de Chambre", ru: "Костюм Французской Горничной" },
    UiString { key: "shop.item.maid_outfit_ITEM.desc", en: "A classic Maid Outfit for a classy Witch.", ar: "زي خادمة كلاسيكي لساحرة راقية.", zh: "经典女仆装配优雅的女巫.", fr: "Une tenue de femme de chambre classique pour une sorcière chic.", ru: "Классический наряд горничной для классной ведьмы." },
    UiString { key: "shop.item.leg1_scroll_ITEM.name", en: "The Elder Scroll", ar: "المخطوطة العتيقة", zh: "上古卷轴", fr: "", ru: "Древний свиток" },
    UiString { key: "shop.item.leg1_scroll_ITEM.desc", en: "Scroll showcasing various development stages from the original version of the game and concept art by Akabur.", ar: "مخطوطة بتوري مراحل تطوير مختلفة من النسخة الأصلية للعبة وفن المفاهيم من أكابور.", zh: "展示了游戏原版和概念艺术的各个发展阶段.", fr: "", ru: "Свиток, демонстрирующий различные этапы разработки оригинальной версии игры и концепт-арт от Акабура." },
    UiString { key: "shop.outfit.ast_outfit_daphne.name", en: "Daphne Costume", ar: "زي دافني", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_daphne.desc", en: "Perfect for storing your Booby snacks.", ar: "مثالية لتحطي فيها سناكات صدرك.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_goth_princess.name", en: "Goth Princess Outfit", ar: "زي الأميرة الجوث", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_goth_princess.desc", en: "Morally grey, aesthetically black.", ar: "رمادي في الأخلاق، أسود في الشكل.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_tatsumaki.name", en: "Tatsumaki Costume", ar: "زي تاتسوماكي", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_tatsumaki.desc", en: "Elegance with implied destruction.", ar: "أناقة مع تلميح للدمار.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_harness_leather.name", en: "Leather Harness Outfit", ar: "زي الحزام الجلدي", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_harness_leather.desc", en: "Strapped, and ready to jump.", ar: "مربوطة كويس وجاهزة تقفز.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_lingerie_devil.name", en: "Devil Lingerie Outfit", ar: "زي اللانجري الشيطاني", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_lingerie_devil.desc", en: "For when you're feeling a bit devilish.", ar: "لما تحسي إنك شيطانة شوية.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_tennis.name", en: "Tennis Outfit", ar: "زي التنس", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_tennis.desc", en: "This outfit is sure to cause quite a racket amongst the boys.", ar: "الزي ده أكيد هيعمل ضجة كبيرة بين الولاد.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_kitty.name", en: "Kitty Outfit", ar: "زي القطة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_kitty.desc", en: "Warning: May cause the wearer to knock things off shelves.", ar: "تحذير: ممكن يخلي اللي لابساه توقّع الحاجات من على الرفوف.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_asuka.name", en: "Asuka Outfit", ar: "زي أسوكا", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ast_outfit_asuka.desc", en: "The perfect outfit for a girl with attitude.", ar: "الزي المثالي لبنت عندها شخصية.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_cheerleader.name", en: "Ravenclaw Cheerleader Uniform", ar: "زي مشجعات رافنكلو", zh: "拉文克劳啦啦队服", fr: "", ru: "Форма чирлидерши Когтеврана" },
    UiString { key: "shop.outfit.cho_outfit_cheerleader.desc", en: "Ravenclaw! Ravenclaw!", ar: "رافنكلو! رافنكلو!", zh: "拉文克劳! 拉文克劳!", fr: "", ru: "Когтевран! Когтевран!" },
    UiString { key: "shop.outfit.cho_outfit_misty.name", en: "Misty Costume", ar: "زي ميستي", zh: "小霞服", fr: "", ru: "Костюм Мисти" },
    UiString { key: "shop.outfit.cho_outfit_misty.desc", en: "For trainers that want to be the very best! To train them is your cause!", ar: "للمدربين اللي عايزين يبقوا الأفضل! تدريبهم هو هدفك!", zh: "穿上它,努力成为水属性宝可梦大师吧!", fr: "", ru: "Для тренеров, которые хотят быть самыми лучшими! Тренировать их — твоя цель!" },
    UiString { key: "shop.outfit.cho_outfit_party.name", en: "Clubslut Outfit", ar: "طقم كلوب سلَت", zh: "夜店骚货", fr: "", ru: "Наряд клубной шлюшки" },
    UiString { key: "shop.outfit.cho_outfit_party.desc", en: "Release your inner slut with this unique club outfit!", ar: "طلّعي السلَت اللي جواكي بالطقم الكلوب المميز ده!", zh: "用这套特殊的夜店服释放你内心的淫荡吧!", fr: "", ru: "Выпусти свою внутреннюю шлюшку с этим уникальным клубным нарядом!" },
    UiString { key: "shop.outfit.cho_outfit_sailor.name", en: "Sailor Outfit", ar: "طقم البحّار", zh: "水手装", fr: "", ru: "Наряд морячки" },
    UiString { key: "shop.outfit.cho_outfit_sailor.desc", en: "A slutty sailor outfit, perfect for the average cannon swabber.", ar: "طقم بحّار سلَتي، مثالي لأي بحّار مبتدئ.", zh: "一套性感的水手装,非常适合淫荡的水手.", fr: "", ru: "Пошлый наряд морячки, идеально подходящий для среднестатистического драильщика пушек." },
    UiString { key: "shop.outfit.cho_outfit_j_school.name", en: "Japanese School Uniform", ar: "زي مدرسة ياباني", zh: "日本学生服", fr: "", ru: "Японская школьная форма" },
    UiString { key: "shop.outfit.cho_outfit_j_school.desc", en: "A school girl uniform inspired by the land of culture.", ar: "زي بنت مدرسة مستوحى من أرض الثقافة.", zh: "日本中学生上学时所穿的学生服.", fr: "", ru: "Школьная форма, вдохновленная страной культуры." },
    UiString { key: "shop.outfit.cho_outfit_bikini.name", en: "Micro Bikini Set", ar: "طقم بيكيني ميكرو", zh: "迷你比基尼", fr: "", ru: "Комплект микро-бикини" },
    UiString { key: "shop.outfit.cho_outfit_bikini.desc", en: "It's like a regular sized bikini that's shrunk in the wash.", ar: "كأنه بيكيني عادي بس انكمش في الغسيل.", zh: "和普通比基尼差不多,不过一副洗完缩水了的样子.", fr: "", ru: "Это как бикини обычного размера, которое село при стирке." },
    UiString { key: "shop.outfit.cho_outfit_lacelingerie.name", en: "Lace Lingerie Set", ar: "طقم لانجيري دانتيل", zh: "蕾丝内衣", fr: "", ru: "Комплект кружевного белья" },
    UiString { key: "shop.outfit.cho_outfit_lacelingerie.desc", en: "This lingerie set turns even the toughest tomboy into a cute and sexy princess!", ar: "الطقم ده بيحوّل أجدع مسترجلة لأميرة لطيفة ومثيرة!", zh: "这套内衣可以让最强悍的假小子变成可爱性感的小公主!", fr: "", ru: "Этот комплект белья превращает даже самую крутую пацанку в милую и сексуальную принцессу!" },
    UiString { key: "shop.outfit.cho_outfit_dress1.name", en: "Traditional Chinese Dress", ar: "فستان صيني تقليدي", zh: "旗袍", fr: "", ru: "Традиционное китайское платье" },
    UiString { key: "shop.outfit.cho_outfit_dress1.desc", en: "A traditional dress inspired by Chinese culture.", ar: "فستان تقليدي مستوحى من الثقافة الصينية.", zh: "中国和世界华人女性的传统服装,被誉为中国国粹和女性国服.", fr: "", ru: "Традиционное платье, вдохновленное китайской культурой." },
    UiString { key: "shop.outfit.cho_outfit_trainee.name", en: "Sporty Outfit", ar: "طقم رياضي", zh: "运动装", fr: "", ru: "Спортивный наряд" },
    UiString { key: "shop.outfit.cho_outfit_trainee.desc", en: "Great for reducing fat.", ar: "ممتاز لتقليل الدهون.", zh: "非常适合减肥的时候穿.", fr: "", ru: "Отлично подходит для сжигания жира." },
    UiString { key: "shop.outfit.cho_outfit_toon.name", en: "Toonsquad Outfit", ar: "طقم توون سكواد", zh: "大灌篮队服", fr: "", ru: "Наряд Toonsquad" },
    UiString { key: "shop.outfit.cho_outfit_toon.desc", en: "\"Don't ever call me a doll!\" - Some Sexy Bunny", ar: "\"مينادانيش دُول أبدًا!\" - أرنبة مثيرة", zh: "\"别叫我洋娃娃!\" - 某个性感的兔子如是说", fr: "", ru: "\"Никогда не называй меня куколкой!\" - Какая-то сексуальная крольчиха" },
    UiString { key: "shop.outfit.cho_outfit_whora.name", en: "Whora outfit", ar: "طقم وورا", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_whora.desc", en: "This outfit comes equipped with the most essential tools for exploring wet environments.", ar: "الزي ده مجهز بأهم الأدوات لاستكشاف البيئات المبلولة.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_chainmail.name", en: "Chainmail outfit", ar: "طقم درع متسلسل", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_chainmail.desc", en: "The only thing you really need in battle is the helmet.", ar: "الحاجة الوحيدة اللي محتاجها بجد في القتال هي الخوذة.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_chun_li.name", en: "Chun-Li Outfit", ar: "طقم تشون-لي", zh: "春丽套装", fr: "", ru: "Наряд Чунь-Ли" },
    UiString { key: "shop.outfit.cho_outfit_chun_li.desc", en: "For the strongest woman in the world!", ar: "لأقوى امرأة في العالم!", zh: "献给世界上最强大的女人!", fr: "", ru: "Для самой сильной женщины в мире!" },
    UiString { key: "shop.outfit.cho_outfit_bunny.name", en: "Sexy Bunny Costume", ar: "زي أرنبة مثيرة", zh: "性感兔女郎服装", fr: "", ru: "Костюм сексуальной крольчихи" },
    UiString { key: "shop.outfit.cho_outfit_bunny.desc", en: "A costume to turn you into the bunny equivalent of a neko.", ar: "زي يخلّيكي نسخة الأرنبة من النيكو.", zh: "让您成为最性感的兔子.", fr: "", ru: "Костюм, чтобы превратить тебя в кроличий эквивалент нэко." },
    UiString { key: "shop.outfit.cho_outfit_virgin_killer.name", en: "Virgin Killer", ar: "قاتل العذارى", zh: "处男杀手", fr: "", ru: "Убийца девственников" },
    UiString { key: "shop.outfit.cho_outfit_virgin_killer.desc", en: "Disclaimer: Does not actually kill virgins.", ar: "تنبيه: مش بيقتل عذارى فعليًا.", zh: "免责声明:实际上不会真的杀死处男.", fr: "", ru: "Отказ от ответственности: На самом деле не убивает девственников." },
    UiString { key: "shop.outfit.cho_outfit_sheer_nightie.name", en: "Sheer Nightie Set", ar: "طقم قميص نوم شفاف", zh: "透明睡衣套装", fr: "", ru: "Комплект прозрачной ночнушки" },
    UiString { key: "shop.outfit.cho_outfit_sheer_nightie.desc", en: "Like a regular nightie, except you can see through it.", ar: "زي قميص نوم عادي، بس شفاف.", zh: "和普通睡衣一样,不过是透明的.", fr: "", ru: "Как обычная ночнушка, только сквозь нее все видно." },
    UiString { key: "shop.outfit.cho_outfit_sporty_bikini.name", en: "Sporty Bikini Set", ar: "طقم بيكيني رياضي", zh: "运动型比基尼套装", fr: "", ru: "Комплект спортивного бикини" },
    UiString { key: "shop.outfit.cho_outfit_sporty_bikini.desc", en: "A sporty bikini for the more athletic kind of witch.", ar: "بيكيني رياضي للساحرات الرياضيات.", zh: "运动型比基尼,适合喜欢运动的女巫.", fr: "", ru: "Спортивное бикини для более атлетичного типа ведьм." },
    UiString { key: "shop.outfit.cho_outfit_club_dress.name", en: "Club Dress Set", ar: "طقم فستان كلوب", zh: "夜店礼服", fr: "", ru: "Комплект клубного платья" },
    UiString { key: "shop.outfit.cho_outfit_club_dress.desc", en: "The perfect dress set for an outgoing witch.", ar: "طقم الفستان المثالي للساحرة الاجتماعية.", zh: "外向女巫的完美礼服.", fr: "", ru: "Идеальный комплект платья для общительной ведьмы." },
    UiString { key: "shop.outfit.cho_outfit_cowgirl.name", en: "Cow Girl Outfit", ar: "Cow Girl Outfit", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_cowgirl.desc", en: "Holy cow-girl!", ar: "Holy cow-girl!", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_fallout.name", en: "Fallout Onesie Outfit", ar: "Fallout Onesie Outfit", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_fallout.desc", en: "An outfit so good it must be from a mod.", ar: "An outfit so good it must be from a mod.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_mystical_enchantress.name", en: "Mystical Enchantress Outfit", ar: "زي الساحرة الغامضة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_mystical_enchantress.desc", en: "The perfect choice when your wand isn't enough.", ar: "الاختيار المثالي لما العصا ماتكفيش.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_demon_girl.name", en: "Demon Girl Outfit", ar: "زي البنت الشيطانة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_demon_girl.desc", en: "A hot outfit for a hot climate.", ar: "زي سخن لجو سخن.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_bodysuit.name", en: "Transparent Bodysuit Outfit", ar: "زي البودي سوت الشفاف", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_bodysuit.desc", en: "A transparent bodysuit that makes you feel like you're wearing nothing at all.", ar: "بودي سوت شفاف بيخليكي حاسة إنك مش لابسة حاجة خالص.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_ahsoka.name", en: "Ahsoka Outfit", ar: "زي أسوكا", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_ahsoka.desc", en: "A design from a galaxy far, far away.", ar: "تصميم من مجرة بعيدة جداً.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_maid_lingerie.name", en: "Maid Lingerie Outfit", ar: "زي لانجيري الخدامة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_maid_lingerie.desc", en: "The perfect outfit to wear while cleaning up his mess.", ar: "الزي المثالي وانتي بتنضفي الفوضى بتاعته.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.cho_outfit_smurfette.name", en: "Smurfette Costume", ar: "زي سنفورة", zh: "蓝妹妹服", fr: "", ru: "Костюм Смурфетты" },
    UiString { key: "shop.outfit.cho_outfit_smurfette.desc", en: "I'm coming for you, Gargamel.{heart}", ar: "جاياك يا شرشبيل.{heart}", zh: "格格巫,我他妈莱纳.{heart}", fr: "", ru: "Я иду за тобой, Гаргамель.{heart}" },
    UiString { key: "shop.outfit.her_outfit_slutty_schoolgirl.name", en: "Slutty Schoolgirl Outfit", ar: "ملابس طالبة فاضحة", zh: "放荡校服", fr: "Tenue d'étudiante coquine", ru: "Распутная Школьная Форма" },
    UiString { key: "shop.outfit.her_outfit_slutty_schoolgirl.desc", en: "An arguably better version of the regular school outfit.", ar: "نسخة أحسن من الزي المدرسي العادي.", zh: "可以说是普通校服的更好的替代版.", fr: "Une version sans doute meilleure de la uniforme scolaire original.", ru: "Возможно, лучшая версия обычной школьной формы." },
    UiString { key: "shop.outfit.her_outfit_bikini1.name", en: "Rave Bikini Set", ar: "طقم بيكيني ريف", zh: "狂野比基尼", fr: "Ensemble de bikini de Teuf", ru: "Рейв-Бикини" },
    UiString { key: "shop.outfit.her_outfit_bikini1.desc", en: "A Bunch of straps for a bunch of gold!", ar: "شوية أحزمة مقابل شوية ذهب!", zh: "四舍五入等于没穿,带子换金币!", fr: "Un tas de sangles pour un tas d'or!", ru: "Куча ремешков за кучу золота!" },
    UiString { key: "shop.outfit.her_outfit_bikini2.name", en: "Leathered Bikini Set", ar: "طقم بيكيني جلد", zh: "乳胶比基尼", fr: "Ensemble de bikini en cuir", ru: "Кожаное Бикини" },
    UiString { key: "shop.outfit.her_outfit_bikini2.desc", en: "Emits a slight squeaking sound when rubbed.", ar: "بيطلع صوت خفيف لما تتفرك.", zh: "摩擦时会发出吱吱声.", fr: "Émet un léger grincement lorsqu'il est frotté.", ru: "Издает легкий скрип при трении." },
    UiString { key: "shop.outfit.her_outfit_bikini3.name", en: "Sling Bikini Set", ar: "طقم بيكيني رباط", zh: "吊带比基尼", fr: "Ensemble de bikini en V", ru: "Бикини-Слинг" },
    UiString { key: "shop.outfit.her_outfit_bikini3.desc", en: "Slingshot your dignity with one simple trick.", ar: "اطلع كرامتك بحيلة بسيطة واحدة.", zh: "某个阿拉伯公主曾穿过类似的.", fr: "Catapultez votre dignité avec cette astuce très simple.", ru: "Запустите свое достоинство из рогатки одним простым трюком." },
    UiString { key: "shop.outfit.her_outfit_maid.name", en: "French Maid Costume", ar: "زي خادمة فرنسية", zh: "法国女仆装", fr: "Costume de Femme de Chambre", ru: "Костюм Французской Горничной" },
    UiString { key: "shop.outfit.her_outfit_maid.desc", en: "A classic Maid Outfit for a classy Witch.", ar: "زي خادمة كلاسيكي لساحرة راقية.", zh: "经典女仆装配优雅的女巫.", fr: "Une tenue de femme de chambre classique pour une sorcière chic.", ru: "Классический наряд горничной для классной ведьмы." },
    UiString { key: "shop.outfit.her_outfit_poker.name", en: "Poke-her-nips Costume", ar: "زي يخليك تلمس حلماتها", zh: "戳-她的-奶头服", fr: "Tenue de Brêlantte", ru: "Костюм \"Ткни-в-соски\"" },
    UiString { key: "shop.outfit.her_outfit_poker.desc", en: "An outfit that doesn't leave much for the mind's desire, perfect for a lewd card loving girl.", ar: "زي مبيسيبش مجال للخيال، مثالي لبنت بتحب الكروت الفاضحة.", zh: "一套没有留下太多的想象空间,完美且下流淫荡的服装.", fr: "Une tenue qui ne laisse pas beaucoup de place à l'imagination, parfaite pour une fille obscène aimant les cartes.", ru: "Наряд, который мало что оставляет для воображения, идеально подходит для девушки, любящей пошлые карты." },
    UiString { key: "shop.outfit.her_outfit_bunny.name", en: "Sexy Bunny Costume", ar: "زي أرنبة مثيرة", zh: "性感兔女郎服装", fr: "", ru: "Костюм сексуальной крольчихи" },
    UiString { key: "shop.outfit.her_outfit_bunny.desc", en: "What's up doc?", ar: "إيه الأخبار يا دكتور؟", zh: "嘛呢,博士?(兔八哥口头禅)", fr: "Quoi de neuf Docteur?", ru: "Как дела, док?" },
    UiString { key: "shop.outfit.her_outfit_ball.name", en: "Classy Ball Dress", ar: "فستان حفلة راقٍ", zh: "舞会礼服", fr: "Robe de bal chic", ru: "Элегантное Бальное Платье" },
    UiString { key: "shop.outfit.her_outfit_ball.desc", en: "A fancy dress for a fancy witch.", ar: "فستان فخم لساحرة فخمة.", zh: "给女巫穿的奇装异服.", fr: "Une robe chic pour une sorcière chic.", ru: "Шикарное платье для шикарной ведьмы." },
    UiString { key: "shop.outfit.her_outfit_yennefer.name", en: "Yennefer Costume", ar: "زي ينيفر", zh: "叶奈法服", fr: "Costume de Yennefer", ru: "Костюм Йеннифэр" },
    UiString { key: "shop.outfit.her_outfit_yennefer.desc", en: "An outfit that smells of lilac and gooseberries.", ar: "زي ريحته زهر الياسمين وتوت بري.", zh: "一身紫丁香和醋栗的味道.", fr: "Une tenue qui sent le lilas et les groseilles.", ru: "Наряд, пахнущий сиренью и крыжовником." },
    UiString { key: "shop.outfit.her_outfit_bioshock.name", en: "Elizabeth Costume", ar: "زي إليزابيث", zh: "伊丽莎白服", fr: "Costume d'Elizabeth", ru: "Костюм Элизабет" },
    UiString { key: "shop.outfit.her_outfit_bioshock.desc", en: "Flick some coins for this shockingly inspirational outfit.", ar: "رمي شوية فلوس مقابل اللبسة المُلهمَة دي.", zh: "你害怕什么,布克?  我害怕你.", fr: "Faites glisser quelques pièces pour cette tenue fabriqué avec des matériaux BIO, CHOQuant non?", ru: "Подбросьте несколько монет за этот шокирующе вдохновляющий наряд." },
    UiString { key: "shop.outfit.her_outfit_swimsuit.name", en: "One-piece Swimsuit", ar: "مايوه قطعة واحدة", zh: "死库水", fr: "Maillot de bain une pièce", ru: "Слитный Купальник" },
    UiString { key: "shop.outfit.her_outfit_swimsuit.desc", en: "A swimsuit for witches whom love getting wet.", ar: "مايوه للساحرات اللي بيحبوا يتبلوا.", zh: "一件专为喜欢弄得自己湿湿的女巫准备的泳衣.", fr: "Un maillot de bain pour les sorcières qui adorent se mouiller.", ru: "Купальник для ведьм, которые любят промокать." },
    UiString { key: "shop.outfit.her_outfit_egypt.name", en: "Cleopatra Costume", ar: "زي كليوباترا", zh: "克利奥帕特拉七世服", fr: "Costume de Cléopâtre", ru: "Костюм Клеопатры" },
    UiString { key: "shop.outfit.her_outfit_egypt.desc", en: "Become the Cleopatra of your times!", ar: "بقي كليوباترا عصرك!", zh: "成为这个时代的埃及艳后!", fr: "Devenez la Cléopâtre de votre temps!", ru: "Станьте Клеопатрой своего времени!" },
    UiString { key: "shop.outfit.her_outfit_latex_dress.name", en: "Latex Dress", ar: "فستان لاتكس", zh: "紧身衣", fr: "Robe en latex", ru: "Латексное Платье" },
    UiString { key: "shop.outfit.her_outfit_latex_dress.desc", en: "Something you wouldn't normally find in a regular clothing store.", ar: "حاجة مش هتلاقيها في محلات الملابس العادية.", zh: "你在普通服装店是买不到的.", fr: "Quelque chose que vous ne trouveriez pas normalement dans un magasin de vêtements ordinaire.", ru: "То, что обычно не найдешь в обычном магазине одежды." },
    UiString { key: "shop.outfit.her_outfit_nightie.name", en: "Nightie", ar: "قميص نوم", zh: "睡衣", fr: "Nuisette", ru: "Ночнушка" },
    UiString { key: "shop.outfit.her_outfit_nightie.desc", en: "Comfortable alternative for a pyjamas.", ar: "بديل مريح للبيجامة.", zh: "更舒适的替代品.", fr: "Alternative confortable pour un pyjama.", ru: "Удобная альтернатива пижаме." },
    UiString { key: "shop.outfit.her_outfit_teddy.name", en: "Teddy Nightie", ar: "قميص نوم تيدي", zh: "泰迪牌睡衣", fr: "Nuisette en satin", ru: "Пеньюар" },
    UiString { key: "shop.outfit.her_outfit_teddy.desc", en: "A more airy nightdress leaving not much fabric between you and your bed.", ar: "قميص نوم أخف، ما بيسيبش قماش كتير بينك وبين سريرك.", zh: "一件更通风的睡衣,让你可以和你的床单亲密互动.", fr: "Une chemise de nuit plus aérée ne laissant pas beaucoup de tissu entre vous et votre lit.", ru: "Более воздушная ночная сорочка, оставляющая не так много ткани между вами и вашей постелью." },
    UiString { key: "shop.outfit.her_outfit_tifa.name", en: "Tifa Costume", ar: "زي تيفا", zh: "蒂法服", fr: "Costume de Tifa", ru: "Костюм Тифы" },
    UiString { key: "shop.outfit.her_outfit_tifa.desc", en: "An outfit for when your sexual fantasies are just getting started.", ar: "لبس لما فانتازياتك الجنسية لسه بتبدأ.", zh: "3D区不能失去蒂法,就像西方不能失去耶路撒冷d.", fr: "Une tenue pour quand tes fantasmes sexuels ne font que commencer.", ru: "Наряд для тех случаев, когда ваши сексуальные фантазии только начинаются." },
    UiString { key: "shop.outfit.her_outfit_msmarv.name", en: "Miss Marvel Costume", ar: "زي ميس مارفل", zh: "惊奇女士服", fr: "Costume de Miss Marvel", ru: "Костюм Мисс Марвел" },
    UiString { key: "shop.outfit.her_outfit_msmarv.desc", en: "For the girl that likes the lightning bolt better on her chest than her forehead.", ar: "للبنت اللي بتحب البرق على صدرها أكتر من على جبينها.", zh: "给喜欢胸前有闪电而不是额头上有闪电的女孩.", fr: "Pour la fille qui préfère l'éclair sur sa poitrine que sur son front.", ru: "Для девушки, которой молния больше нравится на груди, чем на лбу." },
    UiString { key: "shop.outfit.her_outfit_hslut.name", en: "Hearty Harlot", ar: "قلب العاهرة", zh: "爱心舞者服", fr: "Fille de joie de Cœur", ru: "Сердечная Шлюшка" },
    UiString { key: "shop.outfit.her_outfit_hslut.desc", en: "A sexy dancers outfit with heart-shaped nipple tassels.", ar: "زي راقصة مثير مع شراشيب على شكل قلب على الحلمات.", zh: "带有心形乳头流苏的性感舞服装.", fr: "Une tenue de danseuse sexy avec des pastilles en forme de cœur.", ru: "Наряд сексуальной танцовщицы с кисточками на сосках в форме сердечек." },
    UiString { key: "shop.outfit.her_outfit_croft.name", en: "Lora Craft Costume", ar: "زي لورا كرافت", zh: "劳拉 克劳馥服", fr: "Costume de Lora Craft", ru: "Костюм Лоры Крафт" },
    UiString { key: "shop.outfit.her_outfit_croft.desc", en: "An outfit perfectly suited for exploring deep, dark and moist caverns.\n{size=-4}Disclaimer: This outfit has no association with a character known as Lara Croft. Totally.{/size}", ar: "لبسة مناسبة جدًا لاستكشاف الكهوف العميقة والمظلمة والرطبة.\n{size=-4}إخلاء مسؤولية: الزي ده ملوش علاقة بشخصية اسمها لارا كروفت. خالص.{/size}", zh: "这套服装非常适合探索又暗又湿的洞穴.\n{size=-4}免责声明:这套服装与劳拉 克劳馥这个角色没有任何关系.完全没有.{/size}", fr: "Une tenue parfaitement adaptée pour explorer des cavernes profondes, sombres et humides.\n{size=-4}Avertissement: Cette tenue n'a aucune association avec un personnage connu sous le nom de Lara Croft. Promis.{/size}", ru: "Наряд, идеально подходящий для исследования глубоких, темных и влажных пещер.\n{size=-4}Отказ от ответственности: Этот наряд не имеет никакого отношения к персонажу, известному как Лара Крофт. Совершенно.{/size}" },
    UiString { key: "shop.outfit.her_outfit_witch.name", en: "16th Century Witch Costume", ar: "زي ساحرة القرن 16", zh: "16世纪女巫服", fr: "Costume de sorcière du 16ème siècle", ru: "Костюм Ведьмы 16-го Века" },
    UiString { key: "shop.outfit.her_outfit_witch.desc", en: "An ancient witch costume coming straight from 16th century. Stay away from the burning stakes!", ar: "زي ساحرة قديم جاي من القرن 16. ابعد عن الحطب اللي بتحرق!", zh: "一件来自16世纪的古代女巫服.记得要远离着火的柱子!", fr: "Un ancien costume de sorcière venant tout droit du 16ème siècle. Restez à l'écart des bûchers!", ru: "Древний костюм ведьмы прямиком из 16 века. Держитесь подальше от горящих костров!" },
    UiString { key: "shop.outfit.her_outfit_latex.name", en: "Latex Set", ar: "طقم لاتكس", zh: "乳胶服", fr: "Ensemble en latex", ru: "Латексный Комплект" },
    UiString { key: "shop.outfit.her_outfit_latex.desc", en: "A tight fitting outfit that takes approximately twenty minutes to put on properly.", ar: "لبسة ضيقة بتاخد حوالي عشرين دقيقة تلبسها كويس.", zh: "一件紧身的衣服,大约需要20分钟才能穿好.", fr: "Une tenue moulante qui met environ vingt minutes à s'enfiler correctement.", ru: "Плотно облегающий наряд, надевание которого занимает примерно двадцать минут." },
    UiString { key: "shop.outfit.her_outfit_fishnet.name", en: "Fishnet Set", ar: "طقم شبك", zh: "鱼网内衣", fr: "Ensemble résille", ru: "Комплект в Сеточку" },
    UiString { key: "shop.outfit.her_outfit_fishnet.desc", en: "Disclaimer: Not suitable for actual fish catching.", ar: "إخلاء مسؤولية: مش مناسب لصيد السمك الفعلي.", zh: "免责声明:该内衣不适合捕鱼.", fr: "Avertissement: Ce type de filet n'est pas adapté à la pêche.", ru: "Отказ от ответственности: Не подходит для ловли рыбы." },
    UiString { key: "shop.outfit.her_outfit_fishnet_onepiece.name", en: "Fishnet One-piece", ar: "مايوه شبك قطعة واحدة", zh: "渔网连体衣", fr: "Maillot une pièce en résille", ru: "Слитный Комбинезон в Сеточку" },
    UiString { key: "shop.outfit.her_outfit_fishnet_onepiece.desc", en: "Perfect for containing your daily catch.", ar: "مثالي لحصاد صيدك اليومي.", zh: "非常适合裹住尤物的身体.", fr: "Parfait pour contenir votre dernière prise.", ru: "Идеально подходит для хранения вашего дневного улова." },
    UiString { key: "shop.outfit.her_outfit_lace_dress.name", en: "Lace Dress Outfit", ar: "طقم فستان دانتيل", zh: "", fr: "Tenue de robe en dentelle", ru: "" },
    UiString { key: "shop.outfit.her_outfit_lace_dress.desc", en: "The perfect dress for those who want to feel like they're wearing nothing at all.", ar: "الفستان المثالي للي عايزين يحسوا إنهم مش لابسين حاجة خالص.", zh: "", fr: "La robe parfaite pour ceux qui veulent se sentir comme s'ils ne portaient rien sur la peau.", ru: "" },
    UiString { key: "shop.outfit.her_outfit_heart.name", en: "Heart Lingerie Outfit", ar: "طقم لانجيري قلوب", zh: "", fr: "Tenue de lingerie Cœur", ru: "" },
    UiString { key: "shop.outfit.her_outfit_heart.desc", en: "Some people say this outfit allows someone to touch your heart(s)...", ar: "بيقولوا إن الطقم ده بيخلي حد يلمس قلبك (قلوبك)...", zh: "", fr: "Certaines personnes disent que cette tenue vous touche en plein dans le cœur...", ru: "" },
    UiString { key: "shop.outfit.her_outfit_slytherin_bikini.name", en: "Slytherin Bikini Set", ar: "طقم بيكيني سليذرين", zh: "", fr: "Ensemble de bikini Serpentard", ru: "" },
    UiString { key: "shop.outfit.her_outfit_slytherin_bikini.desc", en: "The perfect bikini for representing Slytherin, or snakes...", ar: "البيكيني المثالي لتمثيل سليذرين، أو التعابين...", zh: "", fr: "Le bikini parfait pour représenter Serpentard, ou des serpents...", ru: "" },
    UiString { key: "shop.outfit.her_outfit_gryffindor_lingerie.name", en: "Gryffindor Lingerie Outfit", ar: "طقم لانجيري جريفندور", zh: "", fr: "Lingerie Gryffindor", ru: "" },
    UiString { key: "shop.outfit.her_outfit_gryffindor_lingerie.desc", en: "Perfect for a Gryffindor student who has nothing to hide...", ar: "مثالي لطالبة جريفندور معندهاش حاجة تخبيها...", zh: "", fr: "Parfait pour une élève de Gryffondor qui n'a rien à cacher...", ru: "" },
    UiString { key: "shop.outfit.her_outfit_mai_shiranui.name", en: "Mai Shiranui Outfit", ar: "زي ماي شيرانوي", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.her_outfit_mai_shiranui.desc", en: "Guaranteed to stun and distract any opponent.", ar: "مضمون يصدم ويشتت أي خصم.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.her_outfit_cheerleader_1.name", en: "Gryffindor Cheerleader Uniform", ar: "زي مشجعة جريفندور", zh: "格兰芬多啦啦队服", fr: "Uniforme de pom-pom girl Gryffondor", ru: "Форма Чирлидерши Гриффиндора" },
    UiString { key: "shop.outfit.her_outfit_cheerleader_1.desc", en: "So daring and bold, sporting red and gold!", ar: "جريء وشجاع، بالأحمر والدهبي!", zh: "大胆的运用红色和金色!", fr: "Courageux et osé, couleurs rouge et doré!", ru: "Такая дерзкая и смелая, щеголяющая красным и золотым!" },
    UiString { key: "shop.outfit.her_outfit_cheerleader_2.name", en: "Gryffindor Cheerleader Plus Uniform", ar: "زي مشجعة جريفندور بلس", zh: "格兰芬多啦啦队服-特制版", fr: "Uniforme de pom-pom girl", ru: "Форма Чирлидерши Гриффиндора Плюс" },
    UiString { key: "shop.outfit.her_outfit_cheerleader_2.desc", en: "For when your teammates need an extra push.", ar: "لما زملائك محتاجين دفعة إضافية.", zh: "当你的队友特别需要鼓励时穿上它吧.", fr: "Pour quand vos coéquipiers ont besoin d'un peu plus d'encouragements.", ru: "Когда вашим товарищам по команде нужен дополнительный толчок." },
    UiString { key: "shop.outfit.lun_outfit_bikini3.name", en: "Rave Bikini Set", ar: "طقم بيكيني ريف", zh: "狂野比基尼", fr: "Ensemble de bikini de Teuf", ru: "Рейв-Бикини" },
    UiString { key: "shop.outfit.lun_outfit_bikini3.desc", en: "Skilfully assembled from scrapped materials.", ar: "متجمع بمهارة من مواد خردة.", zh: "用边角料巧妙组装而成.", fr: "", ru: "Искусно собрано из лома." },
    UiString { key: "shop.outfit.lun_outfit_lace1.name", en: "Lace Lingerie", ar: "لانجري دانتيل", zh: "蕾丝内衣", fr: "", ru: "Кружевное белье" },
    UiString { key: "shop.outfit.lun_outfit_lace1.desc", en: "For a girl that's feeling a bit lacy.", ar: "لبنت حاسة إنها عايزة شوية دانتيل.", zh: "没有人会拒绝蕾丝的.", fr: "", ru: "Для девушки, которая чувствует себя немного кружевной." },
    UiString { key: "shop.outfit.lun_outfit_swimsuit.name", en: "One-piece Swimsuit", ar: "مايوه قطعة واحدة", zh: "死库水", fr: "Maillot de bain une pièce", ru: "Слитный Купальник" },
    UiString { key: "shop.outfit.lun_outfit_swimsuit.desc", en: "Buy this outfit and everything will work out swimmingly.", ar: "اشتري اللبس ده وكل حاجة هتمشي تمام.", zh: "买了衣服走,烦恼都没有.", fr: "", ru: "Купите этот наряд, и все пойдет как по маслу." },
    UiString { key: "shop.outfit.lun_outfit_flight_attendant.name", en: "Flight Attendant Costume", ar: "زي مضيفة طيران", zh: "空姐服", fr: "", ru: "Костюм стюардессы" },
    UiString { key: "shop.outfit.lun_outfit_flight_attendant.desc", en: "An outfit attendants wear in those flying metal things.", ar: "لبس بتلبسه المضيفات في الحاجات المعدنية الطايرة دي.", zh: "就是那些会飞的大铁箱子里的服务员穿的衣服.", fr: "", ru: "Наряд, который носят стюардессы в этих летающих металлических штуках." },
    UiString { key: "shop.outfit.lun_outfit_muggle.name", en: "Muggle Outfit", ar: "لبس ماجل", zh: "麻瓜服", fr: "", ru: "Маггловский наряд" },
    UiString { key: "shop.outfit.lun_outfit_muggle.desc", en: "An outfit that probably at least one muggle somewhere would wear.", ar: "لبس على الأقل ماجل واحد في مكان ما ممكن يلبسه.", zh: "世界上某个地方的麻瓜所穿的衣服.", fr: "", ru: "Наряд, который, вероятно, носил бы хотя бы один маггл где-нибудь." },
    UiString { key: "shop.outfit.lun_outfit_summer.name", en: "Summer Set", ar: "طقم صيفي", zh: "夏日服", fr: "", ru: "Летний комплект" },
    UiString { key: "shop.outfit.lun_outfit_summer.desc", en: "It's pretty hot.", ar: "حر أوي.", zh: "太烧啦.", fr: "", ru: "Довольно жарко." },
    UiString { key: "shop.outfit.lun_outfit_bunny.name", en: "Sexy Bunny Costume", ar: "زي أرنبة مثيرة", zh: "性感兔女郎服装", fr: "", ru: "Костюм сексуальной крольчихи" },
    UiString { key: "shop.outfit.lun_outfit_bunny.desc", en: "A bunny costume for when you're hopping mad.", ar: "زي أرنوبة لما تكوني متنرفزة جداً.", zh: "一脚跳出整个盛夏.", fr: "", ru: "Костюм зайчика для случая, когда ты безумно злишься." },
    UiString { key: "shop.outfit.lun_outfit_party.name", en: "Party Dress", ar: "فستان حفلة", zh: "派对礼服", fr: "", ru: "Вечернее платье" },
    UiString { key: "shop.outfit.lun_outfit_party.desc", en: "A weird dress for a weird girl.", ar: "فستان غريب لبنت غريبة.", zh: "奇怪的裙子配奇怪的女孩.", fr: "", ru: "Странное платье для странной девушки." },
    UiString { key: "shop.outfit.lun_outfit_nightie1.name", en: "Loose-fitting Nightie", ar: "قلانسة واسعة", zh: "宽松睡衣", fr: "", ru: "Свободная ночная рубашка" },
    UiString { key: "shop.outfit.lun_outfit_nightie1.desc", en: "The prefect nightie for a girl with her screws loose.", ar: "القلانسة المثالية لبريفكتة مساميرها مفتّحة.", zh: "大条神经配大条布料,完美.", fr: "", ru: "Идеальная ночная рубашка для девушки с ослабленными винтами." },
    UiString { key: "shop.outfit.lun_outfit_nightie2.name", en: "Nightie", ar: "قميص نوم", zh: "睡衣", fr: "Nuisette", ru: "Ночнушка" },
    UiString { key: "shop.outfit.lun_outfit_nightie2.desc", en: "The perfect garment if you're tired of wearing a pyjamas.", ar: "اللبس المثالي لو زهقت من البيجاما.", zh: "如果你厌倦了普通款式的睡衣,那这将是你完美的替代s.", fr: "", ru: "Идеальная одежда, если вы устали носить пижаму." },
    UiString { key: "shop.outfit.lun_outfit_tanktop.name", en: "Short shorts Outfit", ar: "طقم شورت قصير جدًا", zh: "背心短裤套装", fr: "", ru: "Наряд с короткими шортами" },
    UiString { key: "shop.outfit.lun_outfit_tanktop.desc", en: "If you're not short on cash, then these short shorts and tank top are a great summer gift.", ar: "لو الفلوس مش قصيرة عليك، فالشورت القصير ده والتانك توب هدية صيف رائعة.", zh: "要是你不差钱,那这就是完美的夏日礼物.", fr: "", ru: "Если вы не стеснены в средствах, то эти короткие шорты и майка - отличный летний подарок." },
    UiString { key: "shop.outfit.lun_outfit_bimbo.name", en: "Bimbo Outfit", ar: "طقم البيمبو", zh: "骚骚可浪", fr: "", ru: "Наряд Бимбо" },
    UiString { key: "shop.outfit.lun_outfit_bimbo.desc", en: "An outfit for someone that's either aware, or unaware that they're a bimbo.", ar: "إطلالة لواحدة عارفة، أو مش عارفة، إنها بيمبو.", zh: "为还没意识到自己有多骚的人而准备.", fr: "", ru: "Наряд для той, кто либо осознает, либо не осознает, что она бимбо." },
    UiString { key: "shop.outfit.lun_outfit_cumslut.name", en: "Cumslut Outfit", ar: "طقم قحبة المني", zh: "荡妇装", fr: "", ru: "Наряд Спермошлюхи" },
    UiString { key: "shop.outfit.lun_outfit_cumslut.desc", en: "Shit's fire yo.", ar: "ده شغل نار يا معلم.", zh: "有什么东西真的烧起来了.", fr: "", ru: "Это просто огонь, чувак." },
    UiString { key: "shop.outfit.lun_outfit_latex.name", en: "Latex Outfit", ar: "طقم اللاتيكس", zh: "乳胶套装", fr: "", ru: "Латексный наряд" },
    UiString { key: "shop.outfit.lun_outfit_latex.desc", en: "Rubber up and show off your bouncy personality with this latex outfit!", ar: "البسي المطاط ووري شخصيتك النطّاطة في طقم اللاتيكس ده!", zh: "穿上这套乳胶套装,让你的身体充满弹性,尽显个性魅力!", fr: "", ru: "Натяни резину и покажи свою упругую личность в этом латексном наряде!" },
    UiString { key: "shop.outfit.lun_outfit_flasher.name", en: "Flasher Outfit", ar: "طقم المكشوفة", zh: "露出服", fr: "", ru: "Наряд Эксгибиционистки" },
    UiString { key: "shop.outfit.lun_outfit_flasher.desc", en: "Show them what you got.", ar: "وريهم اللي عندك.", zh: "给他们看看真料.", fr: "", ru: "Покажи им, что у тебя есть." },
    UiString { key: "shop.outfit.lun_outfit_harley_quinn.name", en: "Harley Quinn Outfit", ar: "طقم هارلي كوين", zh: "哈莉 奎因服", fr: "", ru: "Наряд Харли Квинн" },
    UiString { key: "shop.outfit.lun_outfit_harley_quinn.desc", en: "Attractively crazy.", ar: "مجنونة بشكل جذاب.", zh: "混乱的象征.", fr: "", ru: "Привлекательно сумасшедшая." },
    UiString { key: "shop.outfit.lun_outfit_sailor_loon.name", en: "Sailor Loon", ar: "البحّارة المجنونة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_sailor_loon.desc", en: "A magical outfit for a magical girl.", ar: "إطلالة سحرية لبنت سحرية.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_alice.name", en: "Alice Outfit", ar: "طقم أليس", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_alice.desc", en: "A cute dress from a land of wonder, madness and rabbits.", ar: "فستان لطيف من بلد العجائب والجنون والأرانب.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_rebecca.name", en: "Rebecca Outfit", ar: "طقم ريبيكا", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_rebecca.desc", en: "A futuristic fit from the future.", ar: "إطلالة مستقبلية جاية من المستقبل.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_angel.name", en: "Angel Outfit", ar: "طقم الملاك", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_angel.desc", en: "The last pieces of fabric between yourself and heaven.", ar: "آخر قطع قماش بينك وبين الجنة.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_slave_princess.name", en: "Slave Princess Outfit", ar: "طقم الأميرة الجارية", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.lun_outfit_slave_princess.desc", en: "A very old design from a faraway galaxy.", ar: "تصميم قديم جدًا من مجرّة بعيدة أوي.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_priestess.name", en: "Priestess Outfit", ar: "زي الكاهنة", zh: "女祭司装", fr: "", ru: "Наряд Жрицы" },
    UiString { key: "shop.outfit.sus_outfit_priestess.desc", en: "This outfit radiates innocence.", ar: "الزي ده بيشع براءة.", zh: "这套衣服散发着纯真的气息.", fr: "", ru: "Этот наряд излучает невинность." },
    UiString { key: "shop.outfit.sus_outfit_latex1.name", en: "Latex Underwear", ar: "ملابس داخلية لاتكس", zh: "乳胶内衣", fr: "", ru: "Латексное нижнее белье" },
    UiString { key: "shop.outfit.sus_outfit_latex1.desc", en: "Enchanted to prevent chafing.", ar: "مسحورة عشان تمنع الاحتكاك.", zh: "附魔:摩擦保护Ⅳ.", fr: "", ru: "Зачаровано для предотвращения натирания." },
    UiString { key: "shop.outfit.sus_outfit_lace1.name", en: "Lace Lingerie", ar: "لانجري دانتيل", zh: "蕾丝内衣", fr: "", ru: "Кружевное белье" },
    UiString { key: "shop.outfit.sus_outfit_lace1.desc", en: "Perfect for making a girl look even more presentable.", ar: "مثالي عشان تخلي البنت شكلها أحلى.", zh: "让女孩看起来更有气质的完美选择.", fr: "", ru: "Идеально подходит, чтобы сделать девушку еще более презентабельной." },
    UiString { key: "shop.outfit.sus_outfit_head_empty.name", en: "Head Empty Chest Full Outfit", ar: "زي دماغ فاضية صدر مليان", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_head_empty.desc", en: "A real statement piece.", ar: "قطعة بتعمل ستايتمنت.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_xena_warrior_princess.name", en: "Xena Warrior Princess Outfit", ar: "زي زينا أميرة المحاربين", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_xena_warrior_princess.desc", en: "The perfect outfit for tussling with mythological beings.", ar: "الزي المثالي للمعارك مع الكائنات الأسطورية.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_cow.name", en: "Cow Outfit", ar: "زي البقرة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_cow.desc", en: "This outfit brings all the bulls to the field.", ar: "الزي ده بيجيب كل الثيران للحقل.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_garlick.name", en: "Mirabel Garlick Outfit", ar: "زي ميرابل جارليك", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_garlick.desc", en: "It even smells like Garlick.", ar: "حتى ريحته زي جارليك.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_virgin_destroyer.name", en: "Virgin Destroyer Outfit", ar: "زي مدمر العذارى", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_virgin_destroyer.desc", en: "Doesn't actually destroy virgins.", ar: "مش بيدمر العذارى فعلاً.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_frilly_dress.name", en: "Frilly Dress Outfit", ar: "زي الفستان المكشكش", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_frilly_dress.desc", en: "A dress that's designed to be too small.", ar: "فستان متصمم إنه يكون صغير.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_lusty_dress.name", en: "Lusty Dress Outfit", ar: "زي الفستان المثير", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_lusty_dress.desc", en: "A lusty dress, featuring a window into your desires.", ar: "فستان مثير، فيه شباك على رغباتك.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_jorts.name", en: "Jorts Outfit", ar: "زي الجورتس", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_jorts.desc", en: "Bursting at the seams, by design.", ar: "بينفجر من الحواف، بالتصميم.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.sus_outfit_bimbo.name", en: "Bimbo Outfit", ar: "طقم البيمبو", zh: "骚骚可浪", fr: "", ru: "Наряд Бимбо" },
    UiString { key: "shop.outfit.sus_outfit_bimbo.desc", en: "An outfit that leaves very little for the imagination.", ar: "زي مش بيسيب حاجة للخيال.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_school.name", en: "Oldschool School Uniform", ar: "زي مدرسي قديم", zh: "旧校服", fr: "", ru: "Олдскульная школьная форма" },
    UiString { key: "shop.outfit.ton_outfit_school.desc", en: "A very tight school outfit back from 1995!", ar: "زي مدرسي ضيق جداً من سنة 1995!", zh: "一套1995年的紧身校服!", fr: "", ru: "Очень обтягивающая школьная форма из 1995 года!" },
    UiString { key: "shop.outfit.ton_outfit_casual.name", en: "Sexy Casual Outfit", ar: "زي كاجوال مثير", zh: "性感休闲装", fr: "", ru: "Сексуальный повседневный наряд" },
    UiString { key: "shop.outfit.ton_outfit_casual.desc", en: "Leggings make squeaky sounds when rubbed together.", ar: "الليجنز بيعمل صوت صرير لما بيتحكوا ببعض.", zh: "紧身裤在走路摩擦时会发出吱吱声.", fr: "", ru: "Леггинсы издают скрипучие звуки при трении." },
    UiString { key: "shop.outfit.ton_outfit_nightie.name", en: "Nightie", ar: "قميص نوم", zh: "睡衣", fr: "Nuisette", ru: "Ночнушка" },
    UiString { key: "shop.outfit.ton_outfit_nightie.desc", en: "Doesn't leave much for the imagination.", ar: "مش بيسيب حاجة للخيال.", zh: "没有多少想象空间.", fr: "", ru: "Не оставляет много места для воображения." },
    UiString { key: "shop.outfit.ton_outfit_bunny.name", en: "Sexy Bunny Outfit", ar: "زي أرنوبة مثير", zh: "性感兔子装", fr: "", ru: "Сексуальный наряд зайчика" },
    UiString { key: "shop.outfit.ton_outfit_bunny.desc", en: "Vewy sexy :3", ar: "مثير أوي :3", zh: "十分性感:3", fr: "", ru: "Оцень сексуально :3" },
    UiString { key: "shop.outfit.ton_outfit_silky.name", en: "Silky Dress", ar: "فستان حريري", zh: "丝质连衣裙", fr: "", ru: "Шелковое платье" },
    UiString { key: "shop.outfit.ton_outfit_silky.desc", en: "{size=-4}Disclaimer: Madam Mafkin isn't responsible for damaged nipples.{/size}", ar: "{size=-4}تنويه: مدام ماﭬكين مش مسؤولة عن أي ضرر للحلمات.{/size}", zh: "{size=-4}免责声明:摩金夫人不对奶头的磨损负责.{/size}", fr: "", ru: "{size=-4}Отказ от ответственности: Мадам Мафкин не несет ответственности за поврежденные соски.{/size}" },
    UiString { key: "shop.outfit.ton_outfit_skimpy_dress.name", en: "Very Revealing Dress", ar: "فستان مكشوف جداً", zh: "一件非常暴露的衣服", fr: "", ru: "Очень откровенное платье" },
    UiString { key: "shop.outfit.ton_outfit_skimpy_dress.desc", en: "This dress shows quite a bit of cleavage... All of it in fact.", ar: "الفستان ده بيبين صدر كتير... كله في الحقيقة.", zh: "这件衣服露了点乳沟...嗯,亿点点.", fr: "", ru: "Это платье показывает довольно много декольте... На самом деле, все." },
    UiString { key: "shop.outfit.ton_outfit_club_dress.name", en: "Club Dress", ar: "فستان كلوب", zh: "夜店礼服", fr: "", ru: "Клубное платье" },
    UiString { key: "shop.outfit.ton_outfit_club_dress.desc", en: "A sultry muggle dress like this will turn heads at any wizard pub.", ar: "فستان ماجل مثير زي ده هيلفت الأنظار في أي حانة سحرة.", zh: "像这样性感的麻瓜服装在任何一家巫师酒吧都会引起人们的注意.", fr: "", ru: "Такое знойное маггловское платье заставит обернуться в любом волшебном пабе." },
    UiString { key: "shop.outfit.ton_outfit_succubus.name", en: "Succubus Costume", ar: "زي ساكيوبس", zh: "女妖装", fr: "", ru: "Костюм Суккуба" },
    UiString { key: "shop.outfit.ton_outfit_succubus.desc", en: "Hot as hell.", ar: "سخن زي النار.", zh: "女妖都烧死了.", fr: "", ru: "Горячо, как в аду." },
    UiString { key: "shop.outfit.ton_outfit_cavegirl.name", en: "Cavegirl Dress", ar: "فستان بنت الكهف", zh: "石器连衣裙", fr: "", ru: "Платье пещерной девушки" },
    UiString { key: "shop.outfit.ton_outfit_cavegirl.desc", en: "A stone age inspired dress that brings you back to the age of rocking knockers.", ar: "فستان مستوحى من العصر الحجري هيرجعك لعصر البزاز المهزوزة.", zh: "一款以石器时代为灵感的连衣裙,让您回到石器时代.", fr: "", ru: "Платье, вдохновленное каменным веком, которое возвращает вас в эпоху качающихся сисек." },
    UiString { key: "shop.outfit.ton_outfit_pullover.name", en: "Pullover Outfit", ar: "زي البلوفر", zh: "套头运动服", fr: "", ru: "Наряд с пуловером" },
    UiString { key: "shop.outfit.ton_outfit_pullover.desc", en: "An outfit so defined it will make anyone pull over when they spot it.", ar: "زي محدد لدرجة إن أي حد هيوقف يبص لما يشوفه.", zh: "回头率百分百.", fr: "", ru: "Наряд настолько выразительный, что заставит любого остановиться, заметив его." },
    UiString { key: "shop.outfit.ton_outfit_lady_D.name", en: "Lady D Costume", ar: "زي الليدي دي", zh: "迪米特雷斯库夫人的服装", fr: "", ru: "Костюм Леди Д" },
    UiString { key: "shop.outfit.ton_outfit_lady_D.desc", en: "This outfit was once worn by a very tall and scary lady.", ar: "الزي ده كانت بتلبسه ست طويلة ومرعبة جداً.", zh: "这套衣服曾经是一位八尺夫人穿的.", fr: "", ru: "Этот наряд когда-то носила очень высокая и страшная леди." },
    UiString { key: "shop.outfit.ton_outfit_mechanic.name", en: "Mechanic Outfit", ar: "زي الميكانيكية", zh: "机械师套装", fr: "", ru: "Наряд механика" },
    UiString { key: "shop.outfit.ton_outfit_mechanic.desc", en: "If your exhaust pipe needs cleaning, this is the perfect outfit for the occasion!", ar: "لو ماسورة العادم محتاجة تتنضف، ده الزي المثالي للمناسبة!", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_office.name", en: "SECS Outfit", ar: "زي SECS", zh: "SECS套装", fr: "", ru: "Наряд SECS" },
    UiString { key: "shop.outfit.ton_outfit_office.desc", en: "A smart suit for a clever girl.", ar: "بدلة أنيقة لبنت شاطرة.", zh: "聪明女孩的时尚套装.", fr: "", ru: "Умный костюм для умной девушки." },
    UiString { key: "shop.outfit.ton_outfit_one_piece_lingerie.name", en: "One-Piece Lingerie Outfit", ar: "زي لانجري قطعة واحدة", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_one_piece_lingerie.desc", en: "An open front one-piece, tailored to show off one piece of your body, which is the front.", ar: "قطعة واحدة مفتوحة من قدام، متفصلة عشان تبين قطعة واحدة من جسمك، اللي هي القدام.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_leather_harness.name", en: "Leather Harness Outfit", ar: "زي الحزام الجلدي", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_leather_harness.desc", en: "A harness made from the finest, fakest leather, also known as fleather.", ar: "حزام من أجود أنواع الجلد المزيف، المعروف بالفليذر.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_priestess.name", en: "Sexy Priestess Outfit", ar: "زي كاهنة مثير", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_priestess.desc", en: "This outfit will send your cock to heaven.", ar: "الزي ده هيبعت زبرك الجنة.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_bikini_1.name", en: "Simple Bikini Set", ar: "طقم بيكيني بسيط", zh: "朴素比基尼", fr: "", ru: "Простой комплект бикини" },
    UiString { key: "shop.outfit.ton_outfit_bikini_1.desc", en: "It ain't much, but it at least covers the important bits.", ar: "مش كتير، بس على الأقل بيغطي الحتت المهمة.", zh: "虽然布料不多,但至少该遮的都遮了.", fr: "", ru: "Немного, но, по крайней мере, прикрывает важные места." },
    UiString { key: "shop.outfit.ton_outfit_bikini_2.name", en: "Striped Bikini Set", ar: "طقم بيكيني مقلم", zh: "纹比基尼套装", fr: "", ru: "Полосатый комплект бикини" },
    UiString { key: "shop.outfit.ton_outfit_bikini_2.desc", en: "It ain't much, but it at least covers the important bits. Did I mention the stripes?", ar: "مش كتير، بس على الأقل بيغطي الحتت المهمة. قلتلك إنه مقلم؟", zh: "虽然布料不多,但至少该遮的都遮了.我提到这款有条纹了吗?", fr: "", ru: "Немного, но, по крайней мере, прикрывает важные места. Я упоминала полоски?" },
    UiString { key: "shop.outfit.ton_outfit_bikini_3.name", en: "\"For The Queen!\" Bikini Set", ar: "طقم بيكيني \"للملكة!\"", zh: "\"为了女王!\"比基尼套装", fr: "", ru: "Комплект бикини \"За Королеву!\"" },
    UiString { key: "shop.outfit.ton_outfit_bikini_3.desc", en: "This is the way.", ar: "دي الطريقة.", zh: "天佑女皇.", fr: "", ru: "Таков путь." },
    UiString { key: "shop.outfit.ton_outfit_bikini_4.name", en: "American Bikini Set", ar: "طقم بيكيني أمريكي", zh: "美式比基尼套", fr: "", ru: "Американский комплект бикини" },
    UiString { key: "shop.outfit.ton_outfit_bikini_4.desc", en: "Fuck yeah!", ar: "يلا بينا!", zh: "太他妈棒了!American Fuck yeah!", fr: "", ru: "Черт возьми, да!" },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_1.name", en: "Skimpy Swimsuit", ar: "مايوه مكشوف", zh: "紧身泳衣", fr: "", ru: "Откровенный купальник" },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_1.desc", en: "Disclaimer: Translucent swimsuits should not be worn in merman inhabited waters under any circumstance.", ar: "تنويه: المايوهات الشفافة ممنوع لبسها في مياه فيها رجال البحر تحت أي ظرف.", zh: "免责声明：在任何情况下都不应在人鱼居住的水域穿着半透明泳衣.", fr: "", ru: "Отказ от ответственности: Прозрачные купальники ни при каких обстоятельствах не следует носить в водах, населенных тритонами." },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_2.name", en: "Striped Skimpy Swimsuit", ar: "مايوه مكشوف مقلم", zh: "条纹紧身泳衣", fr: "", ru: "Полосатый откровенный купальник" },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_2.desc", en: "A Translucent swimsuit with vertical stripes to make you look even thinner! Or maybe it's the other way around...", ar: "مايوه شفاف بخطوط طولية عشان تبان أرفع! أو يمكن العكس...", zh: "半透明泳衣,带垂直条纹,让你看起来更苗条!或者更...", fr: "", ru: "Прозрачный купальник с вертикальными полосками, чтобы вы выглядели еще стройнее! Или, может, наоборот..." },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_3.name", en: "Freedom Swimsuit", ar: "مايوه الحرية", zh: "自由泳装", fr: "", ru: "Купальник Свободы" },
    UiString { key: "shop.outfit.ton_outfit_swimsuit_3.desc", en: "May attract eagles.", ar: "ممكن يجذب النسور.", zh: "可能会吸引老鹰来教你民主.", fr: "", ru: "Может привлечь орлов." },
    UiString { key: "shop.outfit.ton_outfit_livewire.name", en: "Livewire Outfit", ar: "زي لايف واير", zh: "", fr: "", ru: "" },
    UiString { key: "shop.outfit.ton_outfit_livewire.desc", en: "May conduct electricity.", ar: "ممكن يوصل الكهرباء.", zh: "", fr: "", ru: "" },
    UiString { key: "shop.cat.head", en: "Head", ar: "رأس", zh: "头部", fr: "Tête", ru: "Голова" },
    UiString { key: "shop.subcat.hair", en: "Hair", ar: "شعر", zh: "头发", fr: "Cheveux", ru: "Волосы" },
    UiString { key: "shop.cat.body_art", en: "Body Art", ar: "وشوم", zh: "身体艺术", fr: "Art corporel", ru: "Боди-арт" },
    UiString { key: "shop.subcat.piercings", en: "Piercings", ar: "بيرسينج", zh: "穿孔", fr: "Piercings", ru: "Пирсинг" },
    UiString { key: "shop.subcat.earrings", en: "Earrings", ar: "حلق", zh: "耳环", fr: "Boucles d'oreilles", ru: "Серьги" },
    UiString { key: "shop.cat.outer_wear", en: "Outer Wear", ar: "ملابس خارجية", zh: "外衣", fr: "Vêtements d'extérieur", ru: "Верхняя одежда" },
    UiString { key: "shop.subcat.robes", en: "Robes", ar: "أردية", zh: "长袍", fr: "Robes", ru: "Мантии" },
    UiString { key: "shop.cat.tops", en: "Tops", ar: "توبات", zh: "上装", fr: "Hauts", ru: "Верх" },
    UiString { key: "shop.subcat.shirts", en: "Shirts", ar: "قمصان", zh: "衬衫", fr: "Chemises", ru: "Рубашки" },
    UiString { key: "shop.cat.bottoms", en: "Bottoms", ar: "ملابس سفلية", zh: "下装", fr: "Bas", ru: "Низ" },
    UiString { key: "shop.subcat.skirts", en: "Skirts", ar: "جيبات", zh: "裙子", fr: "Jupes", ru: "Юбки" },
    UiString { key: "shop.cat.underwear", en: "Underwear", ar: "ملابس داخلية", zh: "内衣", fr: "Sous-vêtements", ru: "Нижнее бельё" },
    UiString { key: "shop.subcat.bras", en: "Bras", ar: "برا", zh: "胸罩", fr: "Soutiens-gorge", ru: "Бюстгальтеры" },
    UiString { key: "shop.subcat.panties", en: "Panties", ar: "كلوت", zh: "内裤", fr: "Culottes", ru: "Трусики" },
    UiString { key: "shop.cat.accessories", en: "Accessories", ar: "إكسسوارات", zh: "配饰", fr: "Accessoires", ru: "Аксессуары" },
    UiString { key: "shop.subcat.miscellaneous", en: "Miscellaneous", ar: "متنوعات", zh: "杂项", fr: "Divers", ru: "Разное" },
    UiString { key: "shop.subcat.headgear", en: "Headgear", ar: "غطا الراس", zh: "头饰", fr: "Couvre-chefs", ru: "Головные уборы" },
    UiString { key: "shop.subcat.neckwear", en: "Neckwear", ar: "حاجات الرقبة", zh: "颈饰", fr: "Accessoires de cou", ru: "Шейные украшения" },
    UiString { key: "shop.subcat.dresses", en: "Dresses", ar: "فساتين", zh: "连衣裙", fr: "Robes", ru: "Платья" },
    UiString { key: "shop.subcat.trousers", en: "Trousers", ar: "بنطلونات", zh: "长裤", fr: "Pantalons", ru: "Брюки" },
    UiString { key: "shop.subcat.hosiery", en: "Hosiery", ar: "جوارب", zh: "袜子", fr: "Bas et collants", ru: "Чулки" },
    UiString { key: "shop.subcat.one_pieces", en: "One-Pieces", ar: "قطعة واحدة", zh: "连体衣", fr: "Une pièce", ru: "Цельные" },
    UiString { key: "shop.subcat.gloves", en: "Gloves", ar: "قفازات", zh: "手套", fr: "Gants", ru: "Перчатки" },
    UiString { key: "shop.subcat.midriff_tops", en: "Midriff Tops", ar: "توبات مكشوفة البطن", zh: "露脐上装", fr: "Hauts courts", ru: "Короткие топы" },
    UiString { key: "shop.subcat.knitwear", en: "Knitwear", ar: "ملابس صوف", zh: "针织衫", fr: "Tricots", ru: "Трикотаж" },
    UiString { key: "shop.subcat.makeup", en: "Makeup", ar: "مكياج", zh: "化妆", fr: "Maquillage", ru: "Макияж" },
    UiString { key: "shop.subcat.shorts", en: "Shorts", ar: "شورت", zh: "短裤", fr: "Shorts", ru: "Шорты" },
    UiString { key: "shop.subcat.tattoos", en: "Tattoos", ar: "وشم", zh: "纹身", fr: "Tatouages", ru: "Татуировки" },
    UiString { key: "shop.subcat.glasses", en: "Glasses", ar: "نظارة", zh: "眼镜", fr: "Lunettes", ru: "Очки" },
    UiString { key: "shop.subcat.pubic_hair", en: "Pubic Hair", ar: "شعر العانة", zh: "阴毛", fr: "Poils pubiens", ru: "Лобковые волосы" },
    UiString { key: "shop.cat.hidden", en: "Hidden", ar: "مخفي", zh: "隐藏", fr: "Caché", ru: "Скрытое" },
    UiString { key: "shop.subcat.other", en: "Other", ar: "أخرى", zh: "其他", fr: "Autre", ru: "Другое" },
    UiString { key: "shop.subcat.jackets", en: "Jackets", ar: "جاكيتات", zh: "夹克", fr: "Vestes", ru: "Куртки" },
    UiString { key: "shop.subcat.capes", en: "Capes", ar: "أبطال", zh: "披风", fr: "Capes", ru: "Накидки" },
    UiString { key: "shop.cat.lower_undergarment", en: "Lower Undergarment", ar: "ملابس داخلية سفلية", zh: "下身内衣", fr: "Sous-vêtement bas", ru: "Нижнее бельё (низ)" },
    UiString { key: "shop.cat.upper_undergarment", en: "Upper Undergarment", ar: "ملابس داخلية علوية", zh: "上身内衣", fr: "Sous-vêtement haut", ru: "Нижнее бельё (верх)" },
    UiString { key: "shop.cat.upper_body", en: "Upper Body", ar: "الجزء العلوي", zh: "上半身", fr: "Haut du corps", ru: "Верх тела" },
    UiString { key: "shop.cat.lower_body", en: "Lower Body", ar: "الجزء السفلي", zh: "下半身", fr: "Bas du corps", ru: "Низ тела" },
    UiString { key: "shop.cat.misc", en: "Misc", ar: "متفرقات", zh: "杂项", fr: "Divers", ru: "Разное" },
    UiString { key: "shop.subcat.accessory", en: "Accessory", ar: "إكسسوار", zh: "配饰", fr: "Accessoire", ru: "Аксессуар" },
    UiString { key: "shop.subcat.coats", en: "Coats", ar: "معاطف", zh: "外套", fr: "Manteaux", ru: "Пальто" },
    UiString { key: "shop.subcat.prosthetics", en: "Prosthetics", ar: "أطراف صناعية", zh: "义体", fr: "Prothèses", ru: "Протезы" },
];

// ------------------------------------------------------------- tables

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalizationStats {
    pub entries: usize,
    pub dialogue: usize,
    pub strings: usize,
    pub style: usize,
    pub python: usize,
    /// Text entries still equal to the English source.
    pub untranslated: usize,
    pub empty_text: usize,
    pub parse_errors: usize,
    /// Effective arena size: plain entries + speaker variants.
    pub arena_entries: usize,
    pub plain_entries: usize,
    pub speaker_variants: usize,
    pub id_entries: usize,
}

/// A parsed JSONL table: effective arena for the loader plus the
/// id index. Resident only while a program loads in this language
/// (the loader drops its config after flattening), like Arabic.
pub struct LocalizationTable {
    pub code: String,
    pub stats: LocalizationStats,
    by_en: Translations,
    by_id: Translations,
}

impl LocalizationTable {
    /// Arena for `LoaderConfig::translations` (Rc-shared clone).
    pub fn translations(&self) -> Translations {
        self.by_en.clone()
    }
    pub fn get_en(&self, en: &str) -> Option<&str> {
        self.by_en.get(en)
    }
    pub fn get_speaker(&self, who: &str, en: &str) -> Option<&str> {
        self.by_en
            .get(&format!("{who}\u{1f}{en}"))
            .or_else(|| self.by_en.get(en))
    }
    pub fn get_id(&self, id: &str) -> Option<&str> {
        self.by_id.get(id)
    }

    pub fn parse_jsonl(code: &str, jsonl: &str) -> Result<LocalizationTable, String> {
        let mut stats = LocalizationStats::default();
        // (en, speaker, text) for effective text entries
        let mut rows: Vec<(String, String, String)> = Vec::new();
        let mut id_pairs: Vec<(String, String)> = Vec::new();
        for (line_no, line) in jsonl.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let entry = parse_entry_fields(line)
                .ok_or_else(|| format!("{code}.jsonl:{}: bad JSONL entry", line_no + 1))?;
            if let Some(format) = &entry.format {
                if format != "generic-vn-localization-jsonl/1" {
                    return Err(format!("{code}.jsonl: unknown format {format}"));
                }
                continue;
            }
            stats.entries += 1;
            match entry.kind.as_str() {
                "dialogue" | "string" => {
                    if entry.kind == "dialogue" {
                        stats.dialogue += 1;
                    } else {
                        stats.strings += 1;
                    }
                    if entry.text == entry.en {
                        stats.untranslated += 1;
                    }
                    if entry.text.is_empty() {
                        stats.empty_text += 1;
                    }
                    if entry.parse_error {
                        stats.parse_errors += 1;
                    }
                    if !entry.id.is_empty() {
                        id_pairs.push((entry.id.clone(), entry.text.clone()));
                    }
                    // Effective arena rows only (see module docs).
                    // Empty-source entries are excluded too: a plain
                    // "" key would turn every empty face-change say
                    // line into that entry's text.
                    if !entry.parse_error && !entry.text.is_empty() && !entry.en.is_empty() {
                        rows.push((entry.en, entry.speaker, entry.text));
                    }
                }
                "style" | "python" => {
                    if entry.kind == "style" {
                        stats.style += 1;
                    } else {
                        stats.python += 1;
                    }
                    if !entry.id.is_empty() {
                        id_pairs.push((entry.id, entry.body.join("\n")));
                    }
                }
                other => {
                    return Err(format!(
                        "{code}.jsonl:{}: unknown kind {other:?}",
                        line_no + 1
                    ));
                }
            }
        }

        // Majority vote per English source (plain) and per
        // (source, speaker); ties break to the lexicographically
        // smallest text, as the Arabic table builder did.
        fn majority<'a>(texts: impl Iterator<Item = &'a str>) -> Option<&'a str> {
            let mut counts: HashMap<&'a str, usize> = HashMap::new();
            for t in texts {
                *counts.entry(t).or_insert(0) += 1;
            }
            counts
                .into_iter()
                .min_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)))
                .map(|(t, _)| t)
        }
        let mut by_source: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
        for (en, speaker, text) in &rows {
            by_source.entry(en).or_default().push((speaker, text));
        }
        let mut pairs: Vec<(String, String)> = Vec::with_capacity(by_source.len());
        for (en, variants) in &by_source {
            let plain = majority(variants.iter().map(|(_, t)| *t)).unwrap_or("");
            if plain != *en {
                pairs.push((en.to_string(), plain.to_string()));
                stats.plain_entries += 1;
            }
            let mut by_speaker: HashMap<&str, Vec<&str>> = HashMap::new();
            for (speaker, text) in variants {
                if !speaker.is_empty() {
                    by_speaker.entry(speaker).or_default().push(text);
                }
            }
            for (speaker, texts) in by_speaker {
                let variant = majority(texts.into_iter()).unwrap_or("");
                if variant != plain {
                    pairs.push((format!("{speaker}\u{1f}{en}"), variant.to_string()));
                    stats.speaker_variants += 1;
                }
            }
        }
        let by_en = Translations::from_pairs(pairs);
        stats.arena_entries = by_en.len();
        let by_id = Translations::from_pairs(id_pairs);
        stats.id_entries = by_id.len();
        Ok(LocalizationTable { code: code.to_string(), stats, by_en, by_id })
    }
}

/// Fields the arena builder needs from one JSONL entry. Parsed by a
/// streaming scanner instead of a Json tree per line: 57k small
/// objects with interned keys cost ~1.5 s of the language-switch
/// load; the scanner allocates only the captured strings.
#[derive(Default)]
struct EntryFields {
    format: Option<String>,
    id: String,
    kind: String,
    speaker: String,
    en: String,
    text: String,
    parse_error: bool,
    body: Vec<String>,
}

fn scan_json_string(bytes: &[u8], mut pos: usize) -> Option<(String, usize)> {
    if bytes.get(pos) != Some(&b'"') {
        return None;
    }
    pos += 1;
    let start = pos;
    let mut out: Option<String> = None;
    loop {
        match *bytes.get(pos)? {
            b'"' => {
                let s = match out {
                    Some(s) => s,
                    None => String::from_utf8_lossy(&bytes[start..pos]).into_owned(),
                };
                return Some((s, pos + 1));
            }
            b'\\' => {
                let buf = out.get_or_insert_with(|| {
                    String::from_utf8_lossy(&bytes[start..pos]).into_owned()
                });
                pos += 1;
                match *bytes.get(pos)? {
                    b'n' => buf.push('\n'),
                    b't' => buf.push('\t'),
                    b'r' => buf.push('\r'),
                    b'b' => buf.push('\u{0008}'),
                    b'f' => buf.push('\u{000c}'),
                    b'u' => {
                        let hex = |p: usize| -> Option<u32> {
                            std::str::from_utf8(bytes.get(p..p + 4)?)
                                .ok()
                                .and_then(|h| u32::from_str_radix(h, 16).ok())
                        };
                        let mut cp = hex(pos + 1)?;
                        pos += 4;
                        if (0xd800..0xdc00).contains(&cp)
                            && bytes.get(pos + 1) == Some(&b'\\')
                            && bytes.get(pos + 2) == Some(&b'u')
                        {
                            if let Some(lo) = hex(pos + 3) {
                                if (0xdc00..0xe000).contains(&lo) {
                                    cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                                    pos += 6;
                                }
                            }
                        }
                        buf.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                    }
                    c => buf.push(c as char),
                }
                pos += 1;
            }
            _ => {
                if let Some(buf) = &mut out {
                    // Copy the whole UTF-8 char.
                    let rest = std::str::from_utf8(&bytes[pos..]).ok()?;
                    let ch = rest.chars().next()?;
                    buf.push(ch);
                    pos += ch.len_utf8();
                } else {
                    pos += 1;
                }
            }
        }
    }
}

/// Skip one JSON value starting at `pos`; returns the position just
/// past it. Strings/arrays/objects nest; literals run to a delimiter.
fn skip_json_value(bytes: &[u8], mut pos: usize) -> Option<usize> {
    match *bytes.get(pos)? {
        b'"' => scan_json_string(bytes, pos).map(|(_, next)| next),
        b'[' | b'{' => {
            let mut depth = 0usize;
            loop {
                match *bytes.get(pos)? {
                    b'"' => pos = scan_json_string(bytes, pos)?.1,
                    b'[' | b'{' => {
                        depth += 1;
                        pos += 1;
                    }
                    b']' | b'}' => {
                        depth -= 1;
                        pos += 1;
                        if depth == 0 {
                            return Some(pos);
                        }
                    }
                    _ => pos += 1,
                }
            }
        }
        _ => {
            while pos < bytes.len() && !matches!(bytes[pos], b',' | b'}' | b']') {
                pos += 1;
            }
            Some(pos)
        }
    }
}

fn parse_entry_fields(line: &str) -> Option<EntryFields> {
    let bytes = line.as_bytes();
    let mut pos = 0usize;
    let ws = |mut p: usize| {
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        p
    };
    pos = ws(pos);
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    pos += 1;
    let mut fields = EntryFields::default();
    loop {
        pos = ws(pos);
        match bytes.get(pos) {
            Some(b'}') => return Some(fields),
            Some(b'"') => {}
            _ => return None,
        }
        let (key, next) = scan_json_string(bytes, pos)?;
        pos = ws(next);
        if bytes.get(pos) != Some(&b':') {
            return None;
        }
        pos = ws(pos + 1);
        match key.as_str() {
            "format" | "id" | "kind" | "speaker" | "en" | "text" => {
                let (value, next) = scan_json_string(bytes, pos)?;
                pos = next;
                match key.as_str() {
                    "format" => fields.format = Some(value),
                    "id" => fields.id = value,
                    "kind" => fields.kind = value,
                    "speaker" => fields.speaker = value,
                    "en" => fields.en = value,
                    _ => fields.text = value,
                }
            }
            "parse_error" => {
                fields.parse_error = bytes[pos..].starts_with(b"true");
                pos = skip_json_value(bytes, pos)?;
            }
            "body" => {
                if bytes.get(pos) == Some(&b'[') {
                    pos += 1;
                    loop {
                        pos = ws(pos);
                        match bytes.get(pos) {
                            Some(b']') => {
                                pos += 1;
                                break;
                            }
                            Some(b'"') => {
                                let (value, next) = scan_json_string(bytes, pos)?;
                                fields.body.push(value);
                                pos = next;
                            }
                            Some(b',') => pos += 1,
                            _ => return None,
                        }
                    }
                } else {
                    pos = skip_json_value(bytes, pos)?;
                }
            }
            _ => pos = skip_json_value(bytes, pos)?,
        }
        pos = ws(pos);
        match bytes.get(pos) {
            Some(b',') => pos += 1,
            Some(b'}') => return Some(fields),
            _ => return None,
        }
    }
}

// Embedded zh/fr/ru tables (deflated JSONL, tools/compress_embedded.py).
// Inflated only when the language is selected; the other two stay
// compressed in .rodata. Arabic keeps its existing TSV and English
// is the source text, so neither has a JSONL table here.
const ZH_DEFLATE: &[u8] = include_bytes!("../../../engine/data/lang/zh.jsonl.deflate");
const ZH_LEN: usize = 22_542_969;
const FR_DEFLATE: &[u8] = include_bytes!("../../../engine/data/lang/fr.jsonl.deflate");
const FR_LEN: usize = 24_251_511;
const RU_DEFLATE: &[u8] = include_bytes!("../../../engine/data/lang/ru.jsonl.deflate");
const RU_LEN: usize = 24_257_685;

/// Parse an embedded JSONL table (`zh` / `fr` / `ru`).
pub fn embedded_table(code: &str) -> Result<LocalizationTable, String> {
    let (deflate, len) = match code {
        "zh" => (ZH_DEFLATE, ZH_LEN),
        "fr" => (FR_DEFLATE, FR_LEN),
        "ru" => (RU_DEFLATE, RU_LEN),
        other => return Err(format!("no embedded JSONL table for {other}")),
    };
    let jsonl = vn_media::inflate::inflate_str(deflate, len)?;
    LocalizationTable::parse_jsonl(code, &jsonl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_data_no_stripping_white_flag_arabic() {
        let langs = languages();
        assert_eq!(langs.len(), 36, "all upstream entries kept");
        let enabled: Vec<&str> = enabled_languages()
            .iter()
            .map(|l| l.code.as_deref().unwrap())
            .collect();
        assert_eq!(enabled, ["en", "ar", "zh", "fr", "ru"]);
        let ar = language("ar").unwrap();
        assert_eq!(ar.label(), "🏳️ العربية");
        assert!(ar.rtl);
        assert_eq!(ar.table.as_deref(), Some("arabic.tsv"));
        assert_eq!(ar.font_bold.as_deref(), Some("tl/arabic/fonts/Tajawal-Bold.ttf"));
        assert_eq!(ar.style_blocks.len(), 12);
        for lang in langs {
            assert_ne!(lang.flag, "🇸🇦", "white flag only for Arabic");
            assert!(!lang.native_name.is_empty());
        }
        // Disabled entries are data, not rendered.
        assert!(language("es").is_some_and(|l| !l.enabled));
        assert!(language("piglatin").is_some_and(|l| l.code.is_none()));
        let zh = language("chinese").unwrap();
        assert_eq!(zh.code.as_deref(), Some("zh"));
        assert_eq!(zh.font_regular.as_deref(), Some("tl/chinese/NotoSansSC-Black.otf"));
        assert_eq!(zh.font_size_scale, 0.8);
    }

    #[test]
    fn language_select_screen_data() {
        let screen = language_select_screen();
        assert_eq!(screen.id, "language_select");
        let labels: Vec<&str> =
            screen.widgets.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(
            labels,
            ["🇬🇧 English", "🏳️ العربية", "🇨🇳 中文", "🇫🇷 Français", "🇷🇺 Русский"]
        );
        for w in &screen.widgets {
            assert!(w.rect.is_valid(), "{} rect {:?}", w.id, w.rect);
            assert_eq!(w.action, ScreenAction::Close);
            assert!(matches!(
                w.effects.as_slice(),
                [Effect::Set { name, .. }] if name == "__language"
            ));
            assert!(w.highlight_if.is_some());
        }
        let encoded = vn_ui::screen::ScreenView {
            id: screen.id.clone(),
            title: screen.title.clone(),
            widgets: screen
                .widgets
                .iter()
                .map(|w| vn_ui::screen::WidgetView {
                    id: w.id.clone(),
                    label: w.label.clone(),
                    tooltip: w.tooltip.clone(),
                    rect: w.rect,
                    enabled: true,
                    highlight: w.id == "lang_ar",
                    image: String::new(),
                })
                .collect(),
        }
        .encode();
        assert!(encoded.contains("lang_ar,🏳️ العربية,العربية"), "{encoded}");
    }

    #[test]
    fn jsonl_arena_majority_speaker_and_no_stripping() {
        let jsonl = concat!(
            "{\"format\":\"generic-vn-localization-jsonl/1\",\"lang\":\"xx\",\"entries\":8}\n",
            "{\"id\":\"dlg:a_1\",\"kind\":\"dialogue\",\"speaker\":\"her\",\"en\":\"Hello [name].\",\"text\":\"Bonjour [name].\"}\n",
            "{\"id\":\"dlg:a_2\",\"kind\":\"dialogue\",\"speaker\":\"gen\",\"en\":\"Hello [name].\",\"text\":\"Salut [name].\"}\n",
            "{\"id\":\"dlg:a_3\",\"kind\":\"dialogue\",\"speaker\":\"her\",\"en\":\"Hello [name].\",\"text\":\"Bonjour [name].\"}\n",
            "{\"id\":\"dlg:a_1\",\"kind\":\"dialogue\",\"speaker\":\"her\",\"en\":\"Hello [name].\",\"text\":\"Bonjour [name].\"}\n",
            "{\"id\":\"dlg:b_1\",\"kind\":\"dialogue\",\"speaker\":\"her\",\"en\":\"Untranslated.\",\"text\":\"Untranslated.\"}\n",
            "{\"id\":\"str:scripts/x.rpy:1\",\"kind\":\"string\",\"en\":\"Save\",\"text\":\"Enregistrer\"}\n",
            "{\"id\":\"style:default\",\"kind\":\"style\",\"name\":\"default\",\"body\":[\"font \\\"x.ttf\\\"\"]}\n",
            "{\"id\":\"python:init\",\"kind\":\"python\",\"body\":[\"gui.text_font = \\\"x.ttf\\\"\"]}\n",
        );
        let table = LocalizationTable::parse_jsonl("xx", jsonl).unwrap();
        assert_eq!(table.stats.entries, 8);
        assert_eq!(table.stats.dialogue, 5);
        assert_eq!(table.stats.untranslated, 1);
        // Plain = majority; gen variant differs and is kept.
        assert_eq!(table.get_en("Hello [name]."), Some("Bonjour [name]."));
        assert_eq!(table.get_speaker("gen", "Hello [name]."), Some("Salut [name]."));
        assert_eq!(table.get_speaker("her", "Hello [name]."), Some("Bonjour [name]."));
        // Untranslated plain entry is not in the effective arena
        // (loader falls back to the source), but the id index and
        // the JSONL keep it.
        assert_eq!(table.get_en("Untranslated."), None);
        assert_eq!(table.get_id("dlg:b_1"), Some("Untranslated."));
        assert_eq!(table.get_en("Save"), Some("Enregistrer"));
        assert_eq!(table.get_id("style:default"), Some("font \"x.ttf\""));
        assert_eq!(table.stats.speaker_variants, 1);
        assert!(LocalizationTable::parse_jsonl("xx", "{\"kind\":\"nope\"}").is_err());
    }

#[test]
    fn ui_table_counts_no_missing_keys() {
        // Milestone 9c coverage, counted exactly: en/ar complete,
        // zh/fr/ru translated where the tl tables (or hand fills)
        // have the string, English fallback elsewhere.
        assert_eq!(UI_STRINGS.len(), 1203); // loader.stub removed v0.9.3
        assert_eq!(
            ui_stats(),
            vec![
                ("en", 1203, 0),
                ("ar", 1203, 0),
                ("zh", 1004, 199),
                ("fr", 973, 230),
                ("ru", 1090, 113),
            ]
        );
        let mut keys = std::collections::BTreeSet::new();
        for s in UI_STRINGS {
            assert!(keys.insert(s.key), "duplicate UI key {}", s.key);
            assert!(!s.en.is_empty() && !s.ar.is_empty(), "{} en/ar", s.key);
            // No missing keys: every key resolves non-empty in
            // every enabled language (fallback included).
            for code in ["en", "ar", "zh", "fr", "ru"] {
                assert!(!s.text(code).is_empty(), "{} {code}", s.key);
                assert_eq!(ui(code, s.key), s.text(code), "{} {code}", s.key);
            }
            // Placeholder sets match across languages.
            let placeholders = |text: &str| {
                let mut set = std::collections::BTreeSet::new();
                let bytes = text.as_bytes();
                for i in 0..bytes.len().saturating_sub(2) {
                    if bytes[i] == b'{' && bytes[i + 1].is_ascii_digit() && bytes[i + 2] == b'}' {
                        set.insert(bytes[i + 1]);
                    }
                }
                set
            };
            let want = placeholders(s.en);
            for cell in [s.ar, s.zh, s.fr, s.ru] {
                if !cell.is_empty() {
                    assert_eq!(placeholders(cell), want, "{} placeholders", s.key);
                }
            }
        }
        // Unknown keys are visible, not a panic; unknown language
        // codes default to Arabic.
        assert_eq!(ui("en", "no.such.key"), "�");
        assert_eq!(ui("xx", "common.close"), "إغلاق");
        assert_eq!(ui("arabic", "common.close"), "إغلاق");
    }

    #[test]
    fn ui_strings_per_screen_area_and_fallback() {
        // One sample per synthetic screen area, en vs ar.
        for (key, en, ar) in [
            ("gui.main_menu", "Main Menu", "القائمة الرئيسية"),
            ("gui.settings", "Settings", "الإعدادات"),
            ("gui.history", "History", "السجل"),
            ("gui.help", "Help", "مساعدة"),
            ("meta.journal", "Journal", "المذكرة"),
            ("meta.achievements", "Achievements", "الإنجازات"),
            ("shop.item_store_title", "Weasley Store", "متجر ويزلي"),
            ("mg.duel_title", "Snape Duel", "مبارزة سناب"),
            ("mg.card_title", "Card Duel", "مبارزة الكروت"),
            ("room.map", "Map", "الخريطة"),
        ] {
            assert_eq!(ui("en", key), en, "{key} en");
            assert_eq!(ui("ar", key), ar, "{key} ar");
        }
        // zh/fr/ru where translations exist.
        assert_eq!(ui("zh", "gui.settings"), "设置");
        assert_eq!(ui("fr", "gui.settings"), "Paramètres");
        assert_eq!(ui("ru", "gui.settings"), "Настройки");
        assert_eq!(ui("zh", "meta.achievements"), "成就");
        assert_eq!(ui("fr", "meta.achievements"), "Succès");
        assert_eq!(ui("ru", "meta.achievements"), "Достижения");
        // Documented English fallback: zh achievements are
        // untranslated in the tl tree; tutorial bodies have no
        // tl source in any of zh/fr/ru.
        assert_eq!(ui("zh", "achievement.gold.name"), "Gold Digger");
        assert_eq!(ui("fr", "achievement.gold.name"), "Chercheur d'or");
        assert!(ui("zh", "tutorial.map.body").starts_with("The map allows you"));
        assert_eq!(ui("ru", "tutorial.map.title"), "Путешествия и карта");
        // Templates substitute positionally in every language.
        assert_eq!(ui_fmt("en", "common.page_of", &["2", "5"]), "Page 2 of 5");
        assert_eq!(ui_fmt("ar", "common.page_of", &["2", "5"]), "صفحة 2 من 5");
        assert_eq!(ui_fmt("ar", "common.percent", &["42"]), "42٪");
        assert_eq!(ui_fmt("en", "common.percent", &["42"]), "42%");
        // Language-select title follows the language; flag rows
        // stay native names.
        assert_eq!(language_select_screen_in("en").title, "Language");
        assert_eq!(language_select_screen_in("ar").title, "اللغة");
        assert_eq!(language_select_screen().title, "اللغة");
        // Stale status lines from before a switch are detected.
        assert!(ui_stale("en", "الإعدادات — الشروحات: مطفأة"));
        assert!(!ui_stale("ar", "الإعدادات — الشروحات: مطفأة"));
        assert!(ui_stale("ar", "Settings — Tutorials: Off"));
        assert!(!ui_stale("en", "Settings — Tutorials: Off"));
        assert!(!ui_stale("en", ""));
        assert!(!ui_stale("ar", "42"));
    }

    #[test]
    fn rtl_direction_integration() {
        assert_eq!(language_direction("ar"), Direction::Rtl);
        assert_eq!(language_direction("arabic"), Direction::Rtl);
        assert_eq!(language_direction("en"), Direction::Ltr);
        assert_eq!(language_direction("xx"), Direction::Ltr);
        assert_eq!(text_direction("en", "مرحبا"), Direction::Rtl);
        assert_eq!(text_direction("ar", "hello"), Direction::Ltr);
        assert_eq!(text_direction("ar", "123 !"), Direction::Rtl);
        assert_eq!(text_direction("en", "123 !"), Direction::Ltr);
        // Typewriter reveal stays cluster-safe through the re-export.
        let mut tw = Typewriter::new("بَّا");
        assert_eq!(tw.advance(1), "بَّ");
        assert_eq!(tw.finish(), "بَّا");
    }

    #[test]
    fn embedded_tables_match_manifest_counts() {
        // Counts from engine/data/lang/manifest.json (extractor).
        for (code, entries, dialogue, strings, untranslated) in [
            ("zh", 57_055, 53_933, 3_114, 5_637),
            ("fr", 60_568, 57_249, 3_311, 43_723),
            ("ru", 56_828, 53_706, 3_114, 5_426),
        ] {
            let table = embedded_table(code).unwrap();
            assert_eq!(table.stats.entries, entries, "{code} entries");
            assert_eq!(table.stats.dialogue, dialogue, "{code} dialogue");
            assert_eq!(table.stats.strings, strings, "{code} strings");
            assert_eq!(table.stats.style, 7, "{code} style");
            assert_eq!(table.stats.python, 1, "{code} python");
            assert_eq!(table.stats.untranslated, untranslated, "{code} untranslated");
            assert!(table.stats.plain_entries > 10_000, "{code} arena {table:?}",
                    table = table.stats);
            // A known early line in every table (astoria chitchat).
            let en = "They have no talent whatsoever, they might as well be Hufflepuffs.";
            let text = table.get_speaker("ast", en).expect("known line");
            assert_ne!(text, en, "{code} known line untranslated");
        }
        let zh = embedded_table("zh").unwrap();
        assert_eq!(zh.stats.parse_errors, 1);
        assert_eq!(
            zh.get_speaker("ast", "Why do we have to do potions with the Gryffindors?"),
            Some("为什么我们要和格兰芬多一起做魔药?")
        );
    }
}
