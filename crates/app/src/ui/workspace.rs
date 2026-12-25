use std::collections::{HashMap, HashSet};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, PromptLevel,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use uuid::Uuid;

use crate::actions::{
    CancelRequest, CloseRequestTab, FocusUrlBar, FormatRequestBody, NewRequestTab, SaveRequest,
    SaveRequestAs, SendRequest, ToggleSplitOrientation, ToggleTheme,
};
use crate::state::request_tab::RequestTabState;
use crate::state::storage::{
    Collections, HISTORY_PAGE_SIZE, HistorySummary, Preferences, RequestDraft, SavedRequest,
    SessionSnapshot, StorageFailureGlobal, StorageGlobal, Store, TabSnapshot, now,
};
use crate::ui::request_pane::render_request_pane;
use crate::ui::response_pane::render_response_pane;
use crate::ui::theme_helpers::{method_color, neo_border_color, neo_shadow};
use crate::ui::themes::{SYSTEM_THEME, ThemeCatalog};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Navigation {
    Collections,
    History,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Folder(Uuid),
    Request(Uuid),
}

#[derive(Clone, Copy)]
enum FormAction {
    NewFolder,
    Rename(Selection),
    Move(Selection),
    SaveAs(Uuid),
}

struct WorkspaceForm {
    action: FormAction,
    input: Entity<InputState>,
    destination: Option<Uuid>,
    _subscription: Subscription,
}

pub struct WorkspaceView {
    pub tabs: Vec<Entity<RequestTabState>>,
    pub active_tab_index: usize,
    pub split_orientation: SplitOrientation,
    focus_handle: FocusHandle,
    store: Option<Store>,
    preferences: Preferences,
    collections: Collections,
    collections_ready: bool,
    themes: ThemeCatalog,
    theme_preview: Option<String>,
    theme_picker: bool,
    settings_open: bool,
    sidebar_open: bool,
    navigation: Navigation,
    selection: Option<Selection>,
    collapsed_folders: HashSet<Uuid>,
    history: Vec<HistorySummary>,
    history_page: usize,
    history_has_more: bool,
    history_search: Entity<InputState>,
    open_search: Entity<InputState>,
    retention_input: Entity<InputState>,
    form: Option<WorkspaceForm>,
    pending_close: Option<Uuid>,
    notice: Option<String>,
    horizontal_sizes: Vec<f32>,
    vertical_sizes: Vec<f32>,
    last_session: Vec<u8>,
    tab_subscriptions: HashMap<Uuid, Subscription>,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx
            .try_global::<StorageGlobal>()
            .map(|global| global.0.clone());
        let mut notice = cx
            .try_global::<StorageFailureGlobal>()
            .map(|failure| failure.0.clone());
        let mut preferences = store
            .as_ref()
            .and_then(|store| match store.preferences() {
                Ok(preferences) => Some(preferences),
                Err(error) => {
                    notice = Some(format!("Could not load preferences: {error}"));
                    None
                }
            })
            .unwrap_or_default();
        let mut collections_ready = !cx.has_global::<StorageFailureGlobal>();
        let collections = store
            .as_ref()
            .and_then(|store| match store.collections(&preferences) {
                Ok(collections) => Some(collections),
                Err(error) => {
                    collections_ready = false;
                    notice = Some(format!("Could not read collections: {error}"));
                    None
                }
            })
            .unwrap_or_default();
        if let Some(store) = &store {
            if let Err(error) = store.prune_history(preferences.retention_days) {
                notice = Some(error.to_string());
            }
        }
        let session = store.as_ref().and_then(|store| match store.session() {
            Ok(session) => session,
            Err(error) => {
                notice = Some(format!("Could not restore session: {error}"));
                None
            }
        });
        let (
            tabs,
            active_tab_index,
            split_orientation,
            sidebar_open,
            horizontal_sizes,
            vertical_sizes,
            navigation,
            selection,
            collapsed_folders,
        ) = if let Some(session) = session.filter(|session| !session.tabs.is_empty()) {
            let tabs: Vec<_> = session
                .tabs
                .into_iter()
                .map(|snapshot| {
                    let outcome = snapshot.last_execution.and_then(|id| {
                        store
                            .as_ref()?
                            .history_entry(id)
                            .ok()
                            .flatten()
                            .map(|entry| entry.outcome)
                    });
                    cx.new(|cx| RequestTabState::restore(snapshot, outcome, window, cx))
                })
                .collect();
            let active = session.active_tab.min(tabs.len() - 1);
            (
                tabs,
                active,
                if session.vertical_split {
                    SplitOrientation::Vertical
                } else {
                    SplitOrientation::Horizontal
                },
                session.sidebar_open,
                session.horizontal_sizes,
                session.vertical_sizes,
                match session.navigation.as_str() {
                    "history" => Navigation::History,
                    "open" => Navigation::Open,
                    _ => Navigation::Collections,
                },
                session.selected_item.map(|id| {
                    if session.selected_item_is_folder {
                        Selection::Folder(id)
                    } else {
                        Selection::Request(id)
                    }
                }),
                session
                    .collapsed_folders
                    .into_iter()
                    .collect::<HashSet<_>>(),
            )
        } else {
            (
                vec![cx.new(|cx| RequestTabState::new("", window, cx))],
                0,
                SplitOrientation::Horizontal,
                true,
                vec![],
                vec![],
                Navigation::Collections,
                None,
                HashSet::new(),
            )
        };
        let themes = ThemeCatalog::new(cx, store.as_ref().map(Store::directory));
        if !themes.contains(&preferences.theme) {
            preferences.theme = SYSTEM_THEME.into();
            if let Some(store) = &store {
                let _ = store.save_preferences(&preferences);
            }
        }
        themes.apply(&preferences.theme, window, cx);
        let history_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search history"));
        let open_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search open requests"));
        let retention_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Days")
                .default_value(
                    preferences
                        .retention_days
                        .map(|days| days.to_string())
                        .unwrap_or_default(),
                )
        });
        let resize = cx.observe_window_bounds(window, |_, _, cx| cx.notify());
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            let id = this
                .theme_preview
                .as_deref()
                .unwrap_or(&this.preferences.theme);
            if id == SYSTEM_THEME {
                this.themes.apply(id, window, cx);
            }
        });
        let search = cx.subscribe_in(&history_search, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.history_page = 0;
                this.refresh_history(cx);
                cx.notify();
            }
        });
        let open_search_subscription =
            cx.subscribe_in(&open_search, window, |_, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let mut this = Self {
            tabs,
            active_tab_index,
            split_orientation,
            focus_handle: cx.focus_handle(),
            store,
            preferences,
            collections,
            collections_ready,
            themes,
            theme_preview: None,
            theme_picker: false,
            settings_open: false,
            sidebar_open,
            navigation,
            selection,
            collapsed_folders,
            history: vec![],
            history_page: 0,
            history_has_more: false,
            history_search,
            open_search,
            retention_input,
            form: None,
            pending_close: None,
            notice,
            horizontal_sizes,
            vertical_sizes,
            last_session: vec![],
            tab_subscriptions: HashMap::new(),
            _subscriptions: vec![appearance, resize, search, open_search_subscription],
        };
        for tab in this.tabs.clone() {
            this.watch_tab(&tab, cx);
        }
        this.refresh_history(cx);
        this
    }

    fn watch_tab(&mut self, tab: &Entity<RequestTabState>, cx: &mut Context<Self>) {
        let id = tab.read(cx).id;
        let subscription = cx.observe(tab, |this, _, cx| {
            this.persist_session(cx);
            if this.navigation == Navigation::History {
                this.refresh_history(cx);
            }
            cx.notify();
        });
        self.tab_subscriptions.insert(id, subscription);
    }

    fn refresh_history(&mut self, cx: &App) {
        if let Some(store) = &self.store {
            match store.history(
                self.history_search.read(cx).value().as_ref(),
                self.history_page,
            ) {
                Ok(mut history) => {
                    if history.is_empty() && self.history_page > 0 {
                        self.history_page = 0;
                        self.refresh_history(cx);
                    } else {
                        self.history_has_more = history.len() > HISTORY_PAGE_SIZE;
                        history.truncate(HISTORY_PAGE_SIZE);
                        self.history = history;
                    }
                }
                Err(error) => self.notice = Some(format!("Could not read history: {error}")),
            }
        }
    }

    fn persist_session(&mut self, cx: &App) {
        let snapshot = SessionSnapshot {
            version: 1,
            tabs: self
                .tabs
                .iter()
                .map(|tab| tab.read(cx).snapshot(cx))
                .collect(),
            active_tab: self.active_tab_index,
            vertical_split: self.split_orientation == SplitOrientation::Vertical,
            sidebar_open: self.sidebar_open,
            navigation: match self.navigation {
                Navigation::Collections => "collections",
                Navigation::History => "history",
                Navigation::Open => "open",
            }
            .into(),
            selected_item: self.selection.map(|item| match item {
                Selection::Folder(id) | Selection::Request(id) => id,
            }),
            selected_item_is_folder: matches!(self.selection, Some(Selection::Folder(_))),
            collapsed_folders: {
                let mut folders: Vec<_> = self.collapsed_folders.iter().copied().collect();
                folders.sort();
                folders
            },
            horizontal_sizes: self.horizontal_sizes.clone(),
            vertical_sizes: self.vertical_sizes.clone(),
        };
        if let Some(store) = &self.store {
            if let Ok(bytes) = serde_json::to_vec(&snapshot) {
                if bytes == self.last_session {
                    return;
                }
                match store.save_session(&snapshot) {
                    Ok(()) => self.last_session = bytes,
                    Err(error) => self.notice = Some(format!("Could not save session: {error}")),
                }
            }
        }
    }

    fn commit_collections(&mut self, collections: Collections, cx: &mut Context<Self>) -> bool {
        if !self.collections_ready {
            self.notice =
                Some("Choose a valid collection directory before modifying requests.".into());
            cx.notify();
            return false;
        }
        if let Some(store) = &self.store {
            match store.collections(&self.preferences) {
                Ok(current) if current != self.collections => {
                    self.notice = Some("Collections changed on disk. Reopen the collection directory in Settings to reload them; your draft is still open.".into());
                    cx.notify();
                    return false;
                }
                Err(error) => {
                    self.notice = Some(format!("Could not read current collections: {error}"));
                    cx.notify();
                    return false;
                }
                _ => {}
            }
            if let Err(error) = store.save_collections(&self.preferences, &collections) {
                self.notice = Some(format!("Could not save collections: {error}"));
                cx.notify();
                return false;
            }
        }
        self.collections = collections;
        cx.notify();
        true
    }

    fn commit_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) -> bool {
        if let Some(store) = &self.store {
            if let Err(error) = store.save_preferences(&preferences) {
                self.notice = Some(format!("Could not save preferences: {error}"));
                cx.notify();
                return false;
            }
        }
        self.preferences = preferences;
        cx.notify();
        true
    }

    pub fn active_tab(&self) -> Entity<RequestTabState> {
        self.tabs[self.active_tab_index].clone()
    }

    fn tab_index(&self, id: Uuid, cx: &App) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.read(cx).id == id)
    }

    fn dirty(&self, tab: &RequestTabState, cx: &App) -> bool {
        tab.is_dirty(
            tab.source
                .and_then(|id| self.collections.request(id))
                .map(|request| &request.draft),
            cx,
        )
    }

    fn append_tab(&mut self, tab: Entity<RequestTabState>, cx: &mut Context<Self>) {
        self.watch_tab(&tab, cx);
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.settings_open = false;
        self.persist_session(cx);
        cx.notify();
    }

    pub fn add_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<RequestTabState> {
        let tab = cx.new(|cx| RequestTabState::new("", window, cx));
        self.append_tab(tab.clone(), cx);
        tab.update(cx, |tab, cx| tab.focus_url(window, cx));
        tab
    }

    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return;
        }
        let id = self.tabs[index].read(cx).id;
        self.tabs[index].update(cx, |tab, cx| tab.cancel(cx));
        self.tabs.remove(index);
        self.tab_subscriptions.remove(&id);
        if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        } else if self.active_tab_index > index {
            self.active_tab_index -= 1;
        }
        self.persist_session(cx);
        cx.notify();
    }

    fn request_close(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index(id, cx) else {
            return;
        };
        if self.tabs.len() <= 1 {
            return;
        }
        if !self.dirty(self.tabs[index].read(cx), cx) {
            self.close_tab(index, cx);
            return;
        }
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Save changes?",
            Some("This request contains unsaved changes."),
            &["Save", "Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(choice) = receiver.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    let Some(index) = this.tab_index(id, cx) else {
                        return;
                    };
                    match choice {
                        0 => {
                            this.pending_close = Some(id);
                            this.save_tab(id, false, window, cx);
                        }
                        1 => this.close_tab(index, cx),
                        _ => {}
                    }
                });
            }
        })
        .detach();
    }

    pub fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab_index = index;
            self.settings_open = false;
            self.persist_session(cx);
            cx.notify();
        }
    }

    pub fn toggle_split(&mut self, cx: &mut Context<Self>) {
        self.split_orientation = match self.split_orientation {
            SplitOrientation::Horizontal => SplitOrientation::Vertical,
            SplitOrientation::Vertical => SplitOrientation::Horizontal,
        };
        self.persist_session(cx);
        cx.notify();
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.theme_picker {
            self.cancel_theme(window, cx);
        } else {
            self.theme_picker = true;
            cx.notify();
        }
    }

    fn preview_theme(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.themes.apply(&id, window, cx);
        self.theme_preview = Some(id);
        cx.notify();
    }

    fn confirm_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.theme_preview.clone() {
            let mut preferences = self.preferences.clone();
            preferences.theme = id;
            if self.commit_preferences(preferences, cx) {
                self.theme_preview = None;
                self.themes.apply(&self.preferences.theme, window, cx);
                self.theme_picker = false;
            }
        }
        cx.notify();
    }

    fn cancel_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_preview = None;
        self.theme_picker = false;
        self.themes.apply(&self.preferences.theme, window, cx);
        cx.notify();
    }

    fn import_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            self.notice = Some("Local storage is unavailable.".into());
            cx.notify();
            return;
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import theme JSON".into()),
        });
        cx.spawn_in(window, async move |this, cx| match receiver.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.first() {
                    let _ = this.update_in(cx, |this, window, cx| {
                        match this.themes.import(path, store.directory()) {
                            Ok(id) => {
                                this.preview_theme(id, window, cx);
                            }
                            Err(error) => {
                                this.notice = Some(format!("Theme import failed: {error}"));
                                cx.notify();
                            }
                        }
                    });
                }
            }
            Ok(Err(error)) => {
                let _ = this.update_in(cx, |this, _, cx| {
                    this.notice = Some(error.to_string());
                    cx.notify();
                });
            }
            _ => {}
        })
        .detach();
    }

    fn remove_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.themes.remove(id) {
            Ok(()) => {
                if !self.themes.contains(&self.preferences.theme) {
                    let mut preferences = self.preferences.clone();
                    preferences.theme = SYSTEM_THEME.into();
                    self.commit_preferences(preferences, cx);
                }
                self.cancel_theme(window, cx);
            }
            Err(error) => {
                self.notice = Some(format!("Could not remove theme: {error}"));
                cx.notify();
            }
        }
    }

    fn selected_folder(&self) -> Option<Uuid> {
        match self.selection {
            Some(Selection::Folder(id)) => Some(id),
            Some(Selection::Request(id)) => {
                self.collections.request(id).map(|request| request.folder)
            }
            None => self.collections.folders.first().map(|folder| folder.id),
        }
    }

    fn open_saved(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.read(cx).source == Some(id))
        {
            self.select_tab(index, cx);
            return;
        }
        let Some(request) = self.collections.request(id).cloned() else {
            return;
        };
        let snapshot = TabSnapshot {
            id: Uuid::new_v4(),
            source: Some(id),
            draft: request.draft,
            last_execution: None,
            active_request_tab: 0,
            active_response_tab: 0,
            pretty_response: true,
        };
        let tab = cx.new(|cx| RequestTabState::restore(snapshot, None, window, cx));
        self.append_tab(tab, cx);
    }

    fn open_history(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = &self.store else {
            return;
        };
        match store.history_entry(id) {
            Ok(Some(entry)) => {
                let mut draft = RequestDraft::from_spec(entry.request);
                let tab_id = Uuid::new_v4();
                draft.spec.id = tab_id;
                let snapshot = TabSnapshot {
                    id: tab_id,
                    source: None,
                    draft,
                    last_execution: Some(id),
                    active_request_tab: 0,
                    active_response_tab: 0,
                    pretty_response: true,
                };
                let tab = cx
                    .new(|cx| RequestTabState::restore(snapshot, Some(entry.outcome), window, cx));
                self.append_tab(tab, cx);
            }
            Ok(None) => {
                self.refresh_history(cx);
                cx.notify();
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                cx.notify();
            }
        }
    }

    fn delete_history(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Some(store) = &self.store {
            if let Err(error) = store.delete_history(id) {
                self.notice = Some(error.to_string());
            }
            self.refresh_history(cx);
            cx.notify();
        }
    }

    fn save_tab(&mut self, id: Uuid, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index(id, cx) else {
            return;
        };
        let tab = self.tabs[index].clone();
        let source = tab.read(cx).source;
        if let Some(source) = source.filter(|_| !save_as) {
            let mut collections = self.collections.clone();
            if let Some(request) = collections
                .requests
                .iter_mut()
                .find(|request| request.id == source)
            {
                request.draft = tab.read(cx).draft(cx);
                if self.commit_collections(collections, cx) {
                    self.finish_saved(id, cx);
                } else {
                    self.pending_close = None;
                }
                return;
            }
        }
        let title = tab.read(cx).tab_title(cx).to_string();
        self.start_form(
            FormAction::SaveAs(id),
            title,
            self.selected_folder(),
            window,
            cx,
        );
    }

    fn finish_saved(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.persist_session(cx);
        if self.pending_close == Some(id) {
            self.pending_close = None;
            if let Some(index) = self.tab_index(id, cx) {
                self.close_tab(index, cx);
            }
        }
        cx.notify();
    }

    fn start_form(
        &mut self,
        action: FormAction,
        name: String,
        destination: Option<Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Name")
                .default_value(name)
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_form(cx);
            }
        });
        self.form = Some(WorkspaceForm {
            action,
            input: input.clone(),
            destination,
            _subscription: subscription,
        });
        self.settings_open = false;
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn submit_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let name = form.input.read(cx).value().trim().to_string();
        let action = form.action;
        let destination = form.destination;
        if name.is_empty() && !matches!(action, FormAction::Move(_)) {
            self.notice = Some("Enter a name.".into());
            cx.notify();
            return;
        }
        let mut collections = self.collections.clone();
        let mut saved_tab = None;
        let mut selection = self.selection;
        match action {
            FormAction::NewFolder => {
                let id = collections.add_folder(name, destination);
                selection = Some(Selection::Folder(id));
            }
            FormAction::Rename(Selection::Folder(id)) => {
                if let Some(folder) = collections
                    .folders
                    .iter_mut()
                    .find(|folder| folder.id == id)
                {
                    folder.name = name;
                }
            }
            FormAction::Rename(Selection::Request(id)) => {
                if let Some(request) = collections
                    .requests
                    .iter_mut()
                    .find(|request| request.id == id)
                {
                    request.draft.spec.name = name.clone();
                    saved_tab = Some((None, id, name));
                }
            }
            FormAction::Move(Selection::Folder(id)) => {
                if let Some(folder) = collections
                    .folders
                    .iter_mut()
                    .find(|folder| folder.id == id)
                {
                    folder.parent = destination;
                }
            }
            FormAction::Move(Selection::Request(id)) => {
                let Some(folder) = destination else {
                    self.notice = Some("Choose a collection or folder.".into());
                    cx.notify();
                    return;
                };
                if let Some(request) = collections
                    .requests
                    .iter_mut()
                    .find(|request| request.id == id)
                {
                    request.folder = folder;
                }
            }
            FormAction::SaveAs(id) => {
                let Some(index) = self.tab_index(id, cx) else {
                    self.form = None;
                    cx.notify();
                    return;
                };
                let folder = destination
                    .unwrap_or_else(|| collections.add_folder("My Collection".into(), None));
                let request_id = Uuid::new_v4();
                let mut draft = self.tabs[index].read(cx).draft(cx);
                draft.spec.id = request_id;
                draft.spec.name = name.clone();
                collections.requests.push(SavedRequest {
                    id: request_id,
                    folder,
                    draft,
                });
                saved_tab = Some((Some(id), request_id, name));
                selection = Some(Selection::Request(request_id));
            }
        }
        if !self.commit_collections(collections, cx) {
            return;
        }
        self.selection = selection;
        self.navigation = Navigation::Collections;
        self.form = None;
        if let Some((tab_id, source, name)) = saved_tab {
            for tab in &self.tabs {
                if tab_id == Some(tab.read(cx).id)
                    || (tab_id.is_none() && tab.read(cx).source == Some(source))
                {
                    tab.update(cx, |tab, cx| {
                        tab.source = Some(source);
                        tab.name = name.clone();
                        cx.notify();
                    });
                }
            }
            if let Some(id) = tab_id {
                self.finish_saved(id, cx);
            }
        }
        self.persist_session(cx);
        cx.notify();
    }

    fn delete_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection else {
            return;
        };
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Delete saved item?",
            Some("Folders include their nested folders and saved requests. Open drafts are kept."),
            &["Delete", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(0) {
                let _ = this.update_in(cx, |this, _, cx| {
                    let mut collections = this.collections.clone();
                    match selection {
                        Selection::Folder(id) => collections.remove_folder(id),
                        Selection::Request(id) => {
                            collections.requests.retain(|request| request.id != id)
                        }
                    }
                    if this.commit_collections(collections, cx) {
                        for tab in &this.tabs {
                            if tab
                                .read(cx)
                                .source
                                .is_some_and(|id| this.collections.request(id).is_none())
                            {
                                tab.update(cx, |tab, cx| {
                                    tab.source = None;
                                    cx.notify();
                                });
                            }
                        }
                        this.selection = None;
                        this.persist_session(cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn choose_collection_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose collections directory".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update_in(cx, |this, _, cx| {
                        let mut preferences = this.preferences.clone();
                        preferences.collection_directory = Some(path);
                        match store.collections(&preferences) {
                            Ok(collections) => {
                                if this.commit_preferences(preferences, cx) {
                                    this.collections = collections;
                                    this.collections_ready = true;
                                    this.selection = None;
                                    for tab in &this.tabs {
                                        if tab.read(cx).source.is_some_and(|id| {
                                            this.collections.request(id).is_none()
                                        }) {
                                            tab.update(cx, |tab, cx| {
                                                tab.source = None;
                                                cx.notify();
                                            });
                                        }
                                    }
                                    this.persist_session(cx);
                                    cx.notify();
                                }
                            }
                            Err(error) => {
                                this.notice = Some(error.to_string());
                                cx.notify();
                            }
                        }
                    });
                }
            }
        })
        .detach();
    }

    fn set_retention(&mut self, days: Option<u32>, cx: &mut Context<Self>) {
        let mut preferences = self.preferences.clone();
        preferences.retention_days = days;
        if self.commit_preferences(preferences, cx) {
            if let Some(store) = &self.store {
                if let Err(error) = store.prune_history(days) {
                    self.notice = Some(error.to_string());
                }
            }
            self.refresh_history(cx);
            cx.notify();
        }
    }

    fn on_send(&mut self, _: &SendRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab().update(cx, |tab, cx| tab.send(window, cx));
    }
    fn on_cancel(&mut self, _: &CancelRequest, _: &mut Window, cx: &mut Context<Self>) {
        self.active_tab().update(cx, |tab, cx| tab.cancel(cx));
    }
    fn on_new_tab(&mut self, _: &NewRequestTab, window: &mut Window, cx: &mut Context<Self>) {
        self.add_tab(window, cx);
    }
    fn on_close_tab(&mut self, _: &CloseRequestTab, window: &mut Window, cx: &mut Context<Self>) {
        self.request_close(self.active_tab().read(cx).id, window, cx);
    }
    fn on_focus_url(&mut self, _: &FocusUrlBar, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.active_tab()
            .update(cx, |tab, cx| tab.focus_url(window, cx));
        cx.notify();
    }
    fn on_format_body(
        &mut self,
        _: &FormatRequestBody,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_tab()
            .update(cx, |tab, cx| tab.format_body(window, cx));
    }
    fn on_toggle_theme(&mut self, _: &ToggleTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_theme(window, cx);
    }
    fn on_toggle_split(
        &mut self,
        _: &ToggleSplitOrientation,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_split(cx);
    }
    fn on_save(&mut self, _: &SaveRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.save_tab(self.active_tab().read(cx).id, false, window, cx);
    }
    fn on_save_as(&mut self, _: &SaveRequestAs, window: &mut Window, cx: &mut Context<Self>) {
        self.save_tab(self.active_tab().read(cx).id, true, window, cx);
    }
}

impl Focusable for WorkspaceView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

mod render;
