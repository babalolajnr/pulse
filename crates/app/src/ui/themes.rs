use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::{
    Theme, ThemeConfig, ThemeMode, ThemeRegistry, ThemeSet, try_parse_background,
};
use gpui_kit::{App, Window};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::state::storage::{StorageResult, atomic_write};

pub const SYSTEM_THEME: &str = "system";

#[derive(Clone)]
pub struct ThemeEntry {
    pub id: String,
    pub config: Rc<ThemeConfig>,
    pub source: Option<PathBuf>,
}

pub struct ThemeCatalog {
    pub entries: Vec<ThemeEntry>,
    defaults: [Rc<ThemeConfig>; 2],
    ui_font: String,
    mono_font: String,
}

impl ThemeCatalog {
    pub fn new(cx: &App, directory: Option<&Path>) -> Self {
        let registry = ThemeRegistry::global(cx);
        let mut catalog = Self {
            entries: vec![],
            defaults: [
                registry.default_light_theme().clone(),
                registry.default_dark_theme().clone(),
            ],
            ui_font: Theme::global(cx).font_family.to_string(),
            mono_font: Theme::global(cx).mono_font_family.to_string(),
        };
        // Built-in themes mirror chalkbyte-v2's sharp-cornered neobrutalist palette
        // (warm stone light canvas / deep obsidian dark canvas, crisp hairline borders).
        for (id, name, dark, colors) in [
            (
                "pulse-light",
                "Pulse Light",
                false,
                [
                    "#e9e8e4", // background (oklch 0.93 0.005 85)
                    "#f4f3f1", // surface / card (oklch 0.965 0.003 85)
                    "#e0deda", // sidebar (oklch 0.90 0.006 85)
                    "#dcdad7", // secondary (oklch 0.89 0.005 85)
                    "#121212", // border (oklch 0.18 0 0)
                    "#1b1b1b", // input border (oklch 0.22 0 0)
                    "#121212", // sidebar border
                    "#040404", // foreground (oklch 0.11 0 0)
                    "#484848", // muted foreground (oklch 0.40 0 0)
                    "#fdd000", // primary: Chalkbyte Gold (oklch 0.87 0.18 93)
                    "#040404", // on-primary
                    "#ffe790", // accent (oklch 0.93 0.11 93)
                ],
            ),
            (
                "pulse-dark",
                "Pulse Dark",
                true,
                [
                    "#020202", // background (oklch 0.09 0 0)
                    "#070707", // surface / card (oklch 0.13 0 0)
                    "#010101", // sidebar (oklch 0.07 0 0)
                    "#141414", // secondary (oklch 0.19 0 0)
                    "#ffffff38", // border (oklch 1 0 0 / 22%)
                    "#ffffff47", // input border (oklch 1 0 0 / 28%)
                    "#ffffff2e", // sidebar border (oklch 1 0 0 / 18%)
                    "#f5f5f5", // foreground (oklch 0.97 0 0)
                    "#989898", // muted foreground (oklch 0.68 0 0)
                    "#fdd506", // primary: Chalkbyte Gold (oklch 0.88 0.18 95)
                    "#020202", // on-primary
                    "#201a03", // accent (oklch 0.22 0.04 95)
                ],
            ),
            (
                "dawn",
                "Dawn",
                false,
                [
                    "#e9e8e4", // background
                    "#f4f3f1", // surface / card
                    "#e0deda", // sidebar
                    "#dcdad7", // secondary
                    "#121212", // border
                    "#1b1b1b", // input border
                    "#121212", // sidebar border
                    "#040404", // foreground
                    "#484848", // muted foreground
                    "#c74007", // primary: Warm Terracotta (oklch 0.56 0.18 38)
                    "#ffffff", // on-primary
                    "#f5dfd4", // accent
                ],
            ),
            (
                "midnight",
                "Midnight",
                true,
                [
                    "#020202", // background
                    "#070707", // surface / card
                    "#010101", // sidebar
                    "#141414", // secondary
                    "#ffffff38", // border
                    "#ffffff47", // input border
                    "#ffffff2e", // sidebar border
                    "#f5f5f5", // foreground
                    "#989898", // muted foreground
                    "#24c27d", // primary: Emerald Green (oklch 0.72 0.16 158)
                    "#020202", // on-primary
                    "#0c281c", // accent
                ],
            ),
        ] {
            let [
                background,
                surface,
                sidebar,
                secondary,
                border,
                input_border,
                sidebar_border,
                foreground,
                muted,
                primary,
                on_primary,
                accent,
            ] = colors;
            let ring = if dark { primary } else { foreground };
            let mut colors = serde_json::Map::new();
            for (key, value) in [
                ("background", background),
                ("foreground", foreground),
                ("border", border),
                ("input.border", input_border),
                ("ring", ring),
                ("caret", primary),
                ("primary.background", primary),
                ("primary.foreground", on_primary),
                ("primary.hover.background", primary),
                ("primary.active.background", primary),
                ("secondary.background", secondary),
                ("secondary.foreground", foreground),
                ("secondary.hover.background", accent),
                ("secondary.active.background", accent),
                ("muted.background", secondary),
                ("muted.foreground", muted),
                ("accent.background", accent),
                ("accent.foreground", if dark { primary } else { foreground }),
                ("sidebar.background", sidebar),
                ("sidebar.foreground", foreground),
                ("sidebar.border", sidebar_border),
                ("sidebar.accent.background", primary),
                ("sidebar.accent.foreground", on_primary),
                ("sidebar.primary.background", primary),
                ("sidebar.primary.foreground", on_primary),
                ("tab_bar.background", sidebar),
                ("tab_bar.segmented.background", secondary),
                ("tab.background", sidebar),
                ("tab.foreground", muted),
                ("tab.active.background", background),
                ("tab.active.foreground", foreground),
                ("table.background", surface),
                ("table.head.background", secondary),
                ("list.background", surface),
                ("list.even.background", background),
                ("list.hover.background", accent),
                ("list.head.background", secondary),
                ("list.active.background", accent),
                ("list.active.border", primary),
                ("popover.background", surface),
                ("popover.foreground", foreground),
                ("link", if dark { primary } else { foreground }),
                ("link.active", primary),
                ("link.hover", primary),
            ] {
                colors.insert(key.to_string(), json!(value));
            }
            colors.insert(
                "selection.background".into(),
                json!(format!("{}40", primary)),
            );
            let patch = json!({
                "name": name, "mode": if dark { "dark" } else { "light" },
                "font.size": 14, "mono_font.size": 13,
                "radius": 0, "radius.lg": 0, "window.radius": 0, "shadow": false,
                "colors": colors,
                "highlight": {
                    "editor.background": surface, "editor.foreground": foreground,
                    "editor.active_line.background": secondary, "editor.line_number": muted,
                    "editor.active_line_number": foreground
                }
            });
            let config = catalog
                .config_from_patch(patch, dark)
                .expect("built-in theme is valid");
            catalog.entries.push(ThemeEntry {
                id: id.into(),
                config,
                source: None,
            });
        }
        if let Some(directory) = directory {
            let themes = directory.join("themes");
            if let Ok(files) = fs::read_dir(themes) {
                let mut paths = files
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                    .collect::<Vec<_>>();
                paths.sort();
                for path in paths {
                    if let Ok(raw) = fs::read_to_string(&path) {
                        if let Ok(entries) = catalog.parse(&raw, &path) {
                            catalog.entries.extend(entries);
                        }
                    }
                }
            }
        }
        catalog
    }

    fn config_from_patch(&self, patch: Value, dark: bool) -> StorageResult<Rc<ThemeConfig>> {
        let mut value = serde_json::to_value(&self.defaults[usize::from(dark)])?;
        merge(
            &mut value,
            json!({ "is_default": false, "font.size": 14, "font.family": self.ui_font, "mono_font.size": 13, "mono_font.family": self.mono_font, "radius": 0, "radius.lg": 0, "window.radius": 0, "shadow": false }),
        );
        merge(&mut value, patch);
        Ok(Rc::new(serde_json::from_value(value)?))
    }

    fn parse(&self, raw: &str, source: &Path) -> StorageResult<Vec<ThemeEntry>> {
        let parsed: ThemeSet = serde_json::from_str(raw)?;
        let value: Value = serde_json::from_str(raw)?;
        let themes = value
            .get("themes")
            .and_then(Value::as_array)
            .ok_or("A theme pack requires a themes array")?;
        if themes.is_empty() || themes.len() > 100 {
            return Err("A theme pack must contain 1–100 themes".into());
        }
        let mut names = std::collections::HashSet::new();
        let mut entries = vec![];
        for (index, (patch, config)) in themes.iter().zip(parsed.themes).enumerate() {
            if config.name.trim().is_empty() || !names.insert(config.name.to_lowercase()) {
                return Err("Theme names must be nonempty and unique within the pack".into());
            }
            if !matches!(
                patch.get("mode").and_then(Value::as_str),
                Some("light" | "dark")
            ) {
                return Err("Each theme requires a light or dark mode".into());
            }
            let colors = patch
                .get("colors")
                .and_then(Value::as_object)
                .ok_or("Each theme requires a colors object")?;
            for required in [
                "background",
                "foreground",
                "primary.background",
                "primary.foreground",
            ] {
                if !colors.get(required).is_some_and(Value::is_string) {
                    return Err(format!("Missing theme color {required}").into());
                }
            }
            for (key, value) in colors {
                if let Some(value) = value.as_str() {
                    try_parse_background(value)
                        .map_err(|_| format!("Invalid theme color: {key}"))?;
                } else if !value.is_null() {
                    return Err(format!("Invalid theme color: {key}").into());
                }
            }
            for size in [config.font_size, config.mono_font_size]
                .into_iter()
                .flatten()
            {
                if !(9.0..=28.0).contains(&size) {
                    return Err("Theme font sizes must be between 9 and 28".into());
                }
            }
            for radius in [config.radius, config.radius_lg, config.window_radius]
                .into_iter()
                .flatten()
            {
                if radius > 32 {
                    return Err("Theme corner radii must be at most 32".into());
                }
            }
            let config = self.config_from_patch(patch.clone(), config.mode.is_dark())?;
            entries.push(ThemeEntry {
                id: format!(
                    "custom:{}:{index}",
                    source
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .ok_or("Invalid theme filename")?
                ),
                config,
                source: Some(source.to_path_buf()),
            });
        }
        Ok(entries)
    }

    pub fn import(&mut self, path: &Path, directory: &Path) -> StorageResult<String> {
        let raw = fs::read_to_string(path)?;
        if raw.len() > 2_000_000 {
            return Err("Theme pack is larger than 2 MB".into());
        }
        let source = directory
            .join("themes")
            .join(format!("{}.json", Uuid::new_v4()));
        let entries = self.parse(&raw, &source)?;
        let id = entries[0].id.clone();
        atomic_write(&source, raw.as_bytes())?;
        self.entries.extend(entries);
        Ok(id)
    }

    pub fn remove(&mut self, id: &str) -> StorageResult<()> {
        let path = self
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.source.clone())
            .ok_or("Only imported themes can be removed")?;
        fs::remove_file(&path)?;
        self.entries
            .retain(|entry| entry.source.as_ref() != Some(&path));
        Ok(())
    }

    pub fn contains(&self, id: &str) -> bool {
        id == SYSTEM_THEME || self.entries.iter().any(|entry| entry.id == id)
    }

    pub fn apply(&self, id: &str, window: &mut Window, cx: &mut App) {
        let id = if id == SYSTEM_THEME || !self.contains(id) {
            if ThemeMode::from(window.appearance()).is_dark() {
                "pulse-dark"
            } else {
                "pulse-light"
            }
        } else {
            id
        };
        if let Some(entry) = self.entries.iter().find(|entry| entry.id == id) {
            let config = entry.config.clone();
            Theme::update(cx, |theme| theme.apply_config(&config));
        }
    }
}

fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                if !value.is_null() {
                    merge(base.entry(key).or_insert(Value::Null), value);
                }
            }
        }
        (base, patch) => *base = patch,
    }
}
