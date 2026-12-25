use gpui_kit::{App, KeyBinding, actions};

actions!(
    pulse,
    [
        SendRequest,
        CancelRequest,
        NewRequestTab,
        CloseRequestTab,
        FocusUrlBar,
        FormatRequestBody,
        ToggleTheme,
        ToggleSplitOrientation,
        SaveRequest,
        SaveRequestAs,
    ]
);

/// Register global keyboard shortcuts for the Pulse workspace.
pub fn register_keybindings(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-enter", SendRequest, None),
        KeyBinding::new("escape", CancelRequest, Some("Workspace")),
        KeyBinding::new("cmd-t", NewRequestTab, None),
        KeyBinding::new("cmd-w", CloseRequestTab, None),
        KeyBinding::new("cmd-s", SaveRequest, None),
        KeyBinding::new("cmd-shift-s", SaveRequestAs, None),
        KeyBinding::new("cmd-l", FocusUrlBar, None),
        KeyBinding::new("cmd-shift-f", FormatRequestBody, None),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-enter", SendRequest, None),
        KeyBinding::new("escape", CancelRequest, Some("Workspace")),
        KeyBinding::new("ctrl-t", NewRequestTab, None),
        KeyBinding::new("ctrl-w", CloseRequestTab, None),
        KeyBinding::new("ctrl-s", SaveRequest, None),
        KeyBinding::new("ctrl-shift-s", SaveRequestAs, None),
        KeyBinding::new("ctrl-l", FocusUrlBar, None),
        KeyBinding::new("ctrl-shift-f", FormatRequestBody, None),
    ]);
}
