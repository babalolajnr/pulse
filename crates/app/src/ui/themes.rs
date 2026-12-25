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
        for (id, name, dark, colors) in [
            (
                "pulse-light",
                "Pulse Light",
                false,
                [
                    "#fbfcfe", "#f0f3f8", "#e5e9f0", "#182235", "#596779", "#4359cb", "#ffffff",
                ],
            ),
            (
                "pulse-dark",
                "Pulse Dark",
                true,
                [
                    "#141820", "#1b212c", "#303847", "#e4e9f2", "#9aa8ba", "#8d9eff", "#101521",
                ],
            ),
            (
                "dawn",
                "Dawn",
                false,
                [
                    "#fffaf3", "#f5ece0", "#e7d9cc", "#332b27", "#76675e", "#a94836", "#fffaf3",
                ],
            ),
            (
                "midnight",
                "Midnight",
                true,
                [
                    "#101c24", "#172a32", "#2c414a", "#d9ede8", "#94aaa9", "#60c9af", "#102c26",
                ],
            ),
        ] {
            let [
                background,
                surface,
                border,
                foreground,
                muted,
                primary,
                on_primary,
            ] = colors;
            let mut colors = serde_json::Map::new();
            for (key, value) in [
                ("background", background),
                ("foreground", foreground),
                ("border", border),
                ("input.border", border),
                ("ring", primary),
                ("caret", primary),
                ("primary.background", primary),
                ("primary.foreground", on_primary),
                ("primary.hover.background", primary),
                ("primary.active.background", primary),
                ("secondary.background", surface),
                ("secondary.foreground", foreground),
                ("secondary.hover.background", border),
                ("secondary.active.background", border),
                ("muted.background", surface),
                ("muted.foreground", muted),
                ("accent.background", surface),
                ("accent.foreground", foreground),
                ("sidebar.background", surface),
                ("sidebar.foreground", foreground),
                ("sidebar.border", border),
                ("sidebar.accent.background", border),
                ("sidebar.accent.foreground", foreground),
                ("sidebar.primary.background", primary),
                ("sidebar.primary.foreground", on_primary),
                ("tab_bar.background", surface),
                ("tab_bar.segmented.background", surface),
                ("tab.background", surface),
                ("tab.foreground", muted),
                ("tab.active.background", background),
                ("tab.active.foreground", foreground),
                ("table.background", background),
                ("table.head.background", surface),
                ("list.background", background),
                ("list.even.background", surface),
                ("list.hover.background", surface),
                ("list.head.background", surface),
                ("list.active.background", surface),
                ("list.active.border", primary),
                ("popover.background", background),
                ("popover.foreground", foreground),
                ("link", primary),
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
                "font.size": 14, "mono_font.size": 13, "radius": 7, "radius.lg": 10,
                "colors": colors,
                "highlight": {
                    "editor.background": background, "editor.foreground": foreground,
                    "editor.active_line.background": surface, "editor.line_number": muted,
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
            json!({ "is_default": false, "font.size": 14, "font.family": self.ui_font, "mono_font.size": 13, "mono_font.family": self.mono_font, "radius": 7, "radius.lg": 10, "window.radius": 0, "shadow": true }),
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
