use std::time::Instant;

use gpui_kit::component::input::{EditorState, InputEvent, InputState, TabSize};
use gpui_kit::component::select::{SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, StyledExt as _};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Subscription, Window, div,
};
use pulse_core::{
    HttpError, HttpMethod, HttpRequestSpec, HttpResponseData, KeyValueRow, RawBodyKind,
    RequestBody, RunningRequest, apply_query_params, parse_query_params, prettify_json,
};
use uuid::Uuid;

use crate::state::HttpEngineGlobal;
use crate::state::storage::{Outcome, RequestDraft, StorageGlobal, TabSnapshot};
use crate::ui::theme_helpers::method_color;

/// Select dropdown item wrapping `HttpMethod` with color-coded display rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodItem {
    pub method: HttpMethod,
}

impl MethodItem {
    pub fn all() -> Vec<Self> {
        HttpMethod::ALL
            .into_iter()
            .map(|method| Self { method })
            .collect()
    }
}

impl SelectItem for MethodItem {
    type Value = HttpMethod;

    fn title(&self) -> SharedString {
        self.method.as_str().into()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(MethodBadge(self.method).into_any_element())
    }

    fn value(&self) -> &Self::Value {
        &self.method
    }
}

#[derive(gpui_kit::IntoElement)]
struct MethodBadge(HttpMethod);

impl RenderOnce for MethodBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .font_semibold()
            .text_color(method_color(self.0, cx.theme()))
            .child(self.0.as_str())
    }
}

/// Request body editor mode in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum BodyMode {
    #[default]
    None,
    Json,
    Xml,
    Html,
    Text,
    FormUrlEncoded,
}

impl BodyMode {
    pub const ALL: [BodyMode; 6] = [
        BodyMode::None,
        BodyMode::Json,
        BodyMode::Xml,
        BodyMode::Html,
        BodyMode::Text,
        BodyMode::FormUrlEncoded,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BodyMode::None => "None",
            BodyMode::Json => "JSON",
            BodyMode::Xml => "XML",
            BodyMode::Html => "HTML",
            BodyMode::Text => "Text",
            BodyMode::FormUrlEncoded => "Form",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&m| m == self).unwrap_or(0)
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(BodyMode::None)
    }

    pub fn raw_kind(self) -> Option<RawBodyKind> {
        match self {
            BodyMode::Json => Some(RawBodyKind::Json),
            BodyMode::Xml => Some(RawBodyKind::Xml),
            BodyMode::Html => Some(RawBodyKind::Html),
            BodyMode::Text => Some(RawBodyKind::Text),
            BodyMode::None | BodyMode::FormUrlEncoded => None,
        }
    }
}

/// Which key-value table a row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KvTableKind {
    Params,
    Headers,
    FormFields,
}

/// Retained UI state for a single key-value row.
pub struct KeyValueRowState {
    pub id: Uuid,
    pub enabled: bool,
    pub description: String,
    pub key_input: Entity<InputState>,
    pub value_input: Entity<InputState>,
    pub _subscriptions: Vec<Subscription>,
}

impl KeyValueRowState {
    pub fn is_blank(&self, cx: &App) -> bool {
        self.key_input.read(cx).value().trim().is_empty()
            && self.value_input.read(cx).value().trim().is_empty()
    }

    pub fn to_core_row(&self, cx: &App) -> KeyValueRow {
        KeyValueRow {
            id: self.id,
            enabled: self.enabled,
            key: self.key_input.read(cx).value().to_string(),
            value: self.value_input.read(cx).value().to_string(),
            description: self.description.clone(),
        }
    }
}

/// Lifecycle state of an HTTP request execution for a tab.
pub enum ExecutionState {
    Idle,
    InFlight {
        started_at: Instant,
        handle: RunningRequest,
    },
    Completed(HttpResponseData),
    Failed(HttpError),
}

impl ExecutionState {
    pub fn is_in_flight(&self) -> bool {
        matches!(self, ExecutionState::InFlight { .. })
    }
}

/// Retained state for a single API request/response tab.
pub struct RequestTabState {
    pub id: Uuid,
    pub source: Option<Uuid>,
    pub last_execution: Option<Uuid>,
    current_execution: Option<Uuid>,
    pub history_notice: Option<SharedString>,
    pub timeout_ms: Option<u64>,
    pub name: String,
    pub method: HttpMethod,
    pub method_select: Entity<SelectState<Vec<MethodItem>>>,
    pub url_input: Entity<InputState>,
    pub params: Vec<KeyValueRowState>,
    pub headers: Vec<KeyValueRowState>,
    pub form_fields: Vec<KeyValueRowState>,
    pub body_mode: BodyMode,
    pub body_editor: Entity<EditorState>,
    pub response_editor: Entity<EditorState>,
    pub active_request_tab: usize,
    pub active_response_tab: usize,
    pub pretty_response: bool,
    pub format_error: Option<SharedString>,
    pub copied_notice: bool,
    pub export_notice: Option<SharedString>,
    pub execution: ExecutionState,
    syncing_url_params: bool,
    request_generation: u64,
    initial_draft: Option<RequestDraft>,
    _subscriptions: Vec<Subscription>,
}

impl RequestTabState {
    pub fn new(
        initial_url: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_url = initial_url.into();

        let method_select = cx
            .new(|cx| SelectState::new(MethodItem::all(), Some(IndexPath::default()), window, cx));

        let url_input = cx.new(|cx| {
            let mut state =
                InputState::new(window, cx).placeholder("https://api.example.com/v1/resource");
            if !initial_url.is_empty() {
                state = state.default_value(initial_url.clone());
            }
            state
        });

        let body_editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("json")
                .line_number(true)
                .folding(true)
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
        });

        let response_editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("json")
                .line_number(true)
                .folding(true)
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
        });

        let method_sub = cx.subscribe_in(&method_select, window, |this, _, event, _, cx| {
            if let SelectEvent::Confirm(Some(method)) = event {
                this.method = *method;
                cx.notify();
            }
        });

        let url_sub = cx.subscribe_in(
            &url_input,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.sync_url_to_params(window, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.send(window, cx);
                }
                _ => {}
            },
        );
        let body_sub = cx.observe(&body_editor, |_, _, cx| cx.notify());

        let mut tab = Self {
            id: Uuid::new_v4(),
            source: None,
            last_execution: None,
            current_execution: None,
            history_notice: None,
            timeout_ms: Some(30_000),
            name: "Untitled Request".to_string(),
            method: HttpMethod::Get,
            method_select,
            url_input,
            params: Vec::new(),
            headers: Vec::new(),
            form_fields: Vec::new(),
            body_mode: BodyMode::None,
            body_editor,
            response_editor,
            active_request_tab: 0,
            active_response_tab: 0,
            pretty_response: true,
            format_error: None,
            copied_notice: false,
            export_notice: None,
            execution: ExecutionState::Idle,
            syncing_url_params: false,
            request_generation: 0,
            initial_draft: None,
            _subscriptions: vec![method_sub, url_sub, body_sub],
        };

        // Initialize params from initial URL and sensible default headers.
        for row in parse_query_params(&initial_url) {
            let row_state = tab.build_kv_row(KvTableKind::Params, row, window, cx);
            tab.params.push(row_state);
        }
        tab.ensure_trailing_blank_row(KvTableKind::Params, window, cx);

        let default_accept = KeyValueRow::new("Accept", "application/json, */*");
        let accept_state = tab.build_kv_row(KvTableKind::Headers, default_accept, window, cx);
        tab.headers.push(accept_state);
        tab.ensure_trailing_blank_row(KvTableKind::Headers, window, cx);

        tab.ensure_trailing_blank_row(KvTableKind::FormFields, window, cx);
        tab.initial_draft = Some(tab.draft(cx));

        tab
    }

    fn build_kv_row(
        &self,
        kind: KvTableKind,
        row: KeyValueRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> KeyValueRowState {
        let key_placeholder = match kind {
            KvTableKind::Params => "Parameter",
            KvTableKind::Headers => "Header",
            KvTableKind::FormFields => "Field name",
        };

        let key_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder(key_placeholder);
            if !row.key.is_empty() {
                state = state.default_value(row.key.clone());
            }
            state
        });

        let value_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Value");
            if !row.value.is_empty() {
                state = state.default_value(row.value.clone());
            }
            state
        });

        let sub_key = cx.subscribe_in(&key_input, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.on_kv_row_changed(kind, window, cx);
            }
        });
        let sub_val = cx.subscribe_in(&value_input, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.on_kv_row_changed(kind, window, cx);
            }
        });

        KeyValueRowState {
            id: row.id,
            enabled: row.enabled,
            description: row.description,
            key_input,
            value_input,
            _subscriptions: vec![sub_key, sub_val],
        }
    }

    fn rows_mut(&mut self, kind: KvTableKind) -> &mut Vec<KeyValueRowState> {
        match kind {
            KvTableKind::Params => &mut self.params,
            KvTableKind::Headers => &mut self.headers,
            KvTableKind::FormFields => &mut self.form_fields,
        }
    }

    fn ensure_trailing_blank_row(
        &mut self,
        kind: KvTableKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let needs_blank = self
            .rows_mut(kind)
            .last()
            .is_none_or(|row| !row.is_blank(cx));
        if needs_blank {
            let blank = self.build_kv_row(kind, KeyValueRow::empty(), window, cx);
            self.rows_mut(kind).push(blank);
        }
    }

    fn on_kv_row_changed(
        &mut self,
        kind: KvTableKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_trailing_blank_row(kind, window, cx);
        if kind == KvTableKind::Params {
            self.sync_params_to_url(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_kv_row(
        &mut self,
        kind: KvTableKind,
        index: usize,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.rows_mut(kind).get_mut(index) {
            row.enabled = checked;
            if kind == KvTableKind::Params {
                self.sync_params_to_url(window, cx);
            }
            cx.notify();
        }
    }

    pub fn remove_kv_row(
        &mut self,
        kind: KvTableKind,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.rows_mut(kind);
        if index < rows.len() {
            rows.remove(index);
        }
        self.ensure_trailing_blank_row(kind, window, cx);
        if kind == KvTableKind::Params {
            self.sync_params_to_url(window, cx);
        }
        cx.notify();
    }

    fn sync_url_to_params(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing_url_params {
            return;
        }
        self.syncing_url_params = true;

        let raw_url = self.url_input.read(cx).value().to_string();
        let parsed = parse_query_params(&raw_url);
        if self
            .params
            .iter()
            .filter(|row| {
                row.enabled
                    && !row.is_blank(cx)
                    && !row.key_input.read(cx).value().trim().is_empty()
            })
            .map(|row| {
                (
                    row.key_input.read(cx).value(),
                    row.value_input.read(cx).value(),
                )
            })
            .eq(parsed
                .iter()
                .map(|row| (row.key.as_str().into(), row.value.as_str().into())))
        {
            self.syncing_url_params = false;
            return;
        }

        // Preserve enabled row identity where the URL has not changed its value,
        // and retain disabled rows independently of URL edits.
        let mut enabled: Vec<KeyValueRow> = self
            .params
            .iter()
            .filter(|row| row.enabled && !row.is_blank(cx))
            .map(|row| row.to_core_row(cx))
            .collect();
        let disabled: Vec<KeyValueRow> = self
            .params
            .iter()
            .filter(|row| !row.enabled && !row.is_blank(cx))
            .map(|row| row.to_core_row(cx))
            .collect();
        let mut next_rows = Vec::with_capacity(parsed.len() + disabled.len() + 1);
        for row in parsed {
            let matching = enabled
                .iter()
                .position(|previous| previous.key == row.key && previous.value == row.value);
            let row = matching.map(|index| enabled.remove(index)).unwrap_or(row);
            next_rows.push(self.build_kv_row(KvTableKind::Params, row, window, cx));
        }
        for row in disabled {
            next_rows.push(self.build_kv_row(KvTableKind::Params, row, window, cx));
        }
        self.params = next_rows;
        self.ensure_trailing_blank_row(KvTableKind::Params, window, cx);

        self.syncing_url_params = false;
    }

    fn sync_params_to_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing_url_params {
            return;
        }
        self.syncing_url_params = true;

        let current_url = self.url_input.read(cx).value().to_string();
        let param_rows: Vec<KeyValueRow> = self
            .params
            .iter()
            .filter(|r| !r.is_blank(cx))
            .map(|r| r.to_core_row(cx))
            .collect();
        let updated_url = apply_query_params(&current_url, &param_rows);

        if updated_url != current_url {
            self.url_input.update(cx, |state, cx| {
                state.set_value(updated_url, window, cx);
            });
        }

        self.syncing_url_params = false;
    }

    pub fn set_method(&mut self, method: HttpMethod, window: &mut Window, cx: &mut Context<Self>) {
        self.method = method;
        self.method_select.update(cx, |select, cx| {
            select.set_selected_value(&method, window, cx);
        });
        cx.notify();
    }

    pub fn set_url(&mut self, url: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) {
        let url = url.into();
        self.url_input.update(cx, |state, cx| {
            state.set_value(url, window, cx);
        });
        self.sync_url_to_params(window, cx);
        cx.notify();
    }

    pub fn set_body_mode(&mut self, mode: BodyMode, window: &mut Window, cx: &mut Context<Self>) {
        self.body_mode = mode;
        self.format_error = None;
        if let Some(raw_kind) = mode.raw_kind() {
            let lang = raw_kind.editor_language();
            self.body_editor.update(cx, |editor, cx| {
                editor.set_highlighter(lang, cx);
            });
        }
        if mode == BodyMode::FormUrlEncoded {
            self.ensure_trailing_blank_row(KvTableKind::FormFields, window, cx);
        }
        cx.notify();
    }

    pub fn format_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.body_mode != BodyMode::Json {
            return;
        }
        let raw = self.body_editor.read(cx).value().to_string();
        if raw.trim().is_empty() {
            self.format_error = None;
            return;
        }
        match prettify_json(&raw) {
            Ok(formatted) => {
                self.format_error = None;
                self.body_editor.update(cx, |editor, cx| {
                    editor.set_value(formatted, window, cx);
                });
            }
            Err(err) => {
                self.format_error = Some(format!("Invalid JSON: {err}").into());
            }
        }
        cx.notify();
    }

    pub fn focus_url(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.url_input.update(cx, |input, cx| {
            input.focus(window, cx);
        });
    }

    pub fn active_param_count(&self, cx: &App) -> usize {
        self.params
            .iter()
            .filter(|r| r.enabled && !r.key_input.read(cx).value().trim().is_empty())
            .count()
    }

    pub fn active_header_count(&self, cx: &App) -> usize {
        self.headers
            .iter()
            .filter(|r| r.enabled && !r.key_input.read(cx).value().trim().is_empty())
            .count()
    }

    pub fn has_body(&self, cx: &App) -> bool {
        match self.body_mode {
            BodyMode::None => false,
            BodyMode::FormUrlEncoded => self
                .form_fields
                .iter()
                .any(|r| r.enabled && !r.key_input.read(cx).value().trim().is_empty()),
            _ => !self.body_editor.read(cx).value().trim().is_empty(),
        }
    }

    pub fn build_request_spec(&self, cx: &App) -> HttpRequestSpec {
        let params: Vec<KeyValueRow> = self
            .params
            .iter()
            .filter(|r| !r.is_blank(cx))
            .map(|r| r.to_core_row(cx))
            .collect();

        let headers: Vec<KeyValueRow> = self
            .headers
            .iter()
            .filter(|r| !r.is_blank(cx))
            .map(|r| r.to_core_row(cx))
            .collect();

        let body = match self.body_mode {
            BodyMode::None => RequestBody::None,
            BodyMode::FormUrlEncoded => RequestBody::FormUrlEncoded {
                fields: self
                    .form_fields
                    .iter()
                    .filter(|r| !r.is_blank(cx))
                    .map(|r| r.to_core_row(cx))
                    .collect(),
            },
            other => RequestBody::Raw {
                kind: other.raw_kind().unwrap_or(RawBodyKind::Text),
                content: self.body_editor.read(cx).value().to_string(),
            },
        };

        HttpRequestSpec {
            id: self.source.unwrap_or(self.id),
            name: self.name.clone(),
            method: self.method,
            url: self.url_input.read(cx).value().to_string(),
            params,
            headers,
            body,
            timeout_ms: self.timeout_ms,
        }
    }

    pub fn draft(&self, cx: &App) -> RequestDraft {
        RequestDraft {
            spec: self.build_request_spec(cx),
            body_mode: self.body_mode,
            raw_body: self.body_editor.read(cx).value().to_string(),
            form_fields: self
                .form_fields
                .iter()
                .filter(|row| !row.is_blank(cx))
                .map(|row| row.to_core_row(cx))
                .collect(),
        }
    }

    pub fn snapshot(&self, cx: &App) -> TabSnapshot {
        TabSnapshot {
            id: self.id,
            source: self.source,
            draft: self.draft(cx),
            last_execution: self.last_execution,
            active_request_tab: self.active_request_tab,
            active_response_tab: self.active_response_tab,
            pretty_response: self.pretty_response,
        }
    }

    pub fn restore(
        snapshot: TabSnapshot,
        outcome: Option<Outcome>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tab = Self::new(snapshot.draft.spec.url.clone(), window, cx);
        tab.id = snapshot.id;
        tab.source = snapshot.source;
        tab.last_execution = snapshot.last_execution;
        tab.active_request_tab = snapshot.active_request_tab.min(2);
        tab.active_response_tab = snapshot.active_response_tab.min(1);
        tab.pretty_response = snapshot.pretty_response;
        tab.load_draft(snapshot.draft, window, cx);
        if let Some(outcome) = outcome {
            tab.apply_outcome(outcome, window, cx);
        }
        tab
    }

    pub fn load_draft(&mut self, draft: RequestDraft, window: &mut Window, cx: &mut Context<Self>) {
        self.name = draft.spec.name;
        self.timeout_ms = draft.spec.timeout_ms;
        self.set_method(draft.spec.method, window, cx);
        self.syncing_url_params = true;
        if self.url_input.read(cx).value().as_ref() != draft.spec.url {
            self.url_input
                .update(cx, |input, cx| input.set_value(draft.spec.url, window, cx));
        }
        for (kind, rows) in [
            (KvTableKind::Params, draft.spec.params),
            (KvTableKind::Headers, draft.spec.headers),
            (KvTableKind::FormFields, draft.form_fields),
        ] {
            let restored = rows
                .into_iter()
                .map(|row| self.build_kv_row(kind, row, window, cx))
                .collect();
            *self.rows_mut(kind) = restored;
            self.ensure_trailing_blank_row(kind, window, cx);
        }
        self.syncing_url_params = false;
        self.set_body_mode(draft.body_mode, window, cx);
        self.body_editor.update(cx, |editor, cx| {
            editor.set_value(draft.raw_body, window, cx)
        });
        cx.notify();
    }

    pub fn is_dirty(&self, saved: Option<&RequestDraft>, cx: &App) -> bool {
        let current = self.draft(cx);
        if let Some(saved) = saved {
            return &current != saved;
        }
        if self.source.is_some() {
            return true;
        }
        if let Some(initial) = &self.initial_draft {
            // Restored unsaved tabs have fresh editor IDs; compare request values.
            let same_headers = current
                .spec
                .headers
                .iter()
                .map(|row| (&row.key, &row.value, row.enabled))
                .eq(initial
                    .spec
                    .headers
                    .iter()
                    .map(|row| (&row.key, &row.value, row.enabled)));
            return current.spec.name != initial.spec.name
                || !current.spec.url.is_empty()
                || current.spec.method != initial.spec.method
                || !same_headers
                || !current.spec.params.is_empty()
                || current.body_mode != BodyMode::None
                || !current.raw_body.is_empty()
                || !current.form_fields.is_empty();
        }
        false
    }

    pub fn apply_outcome(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.execution = match outcome {
            Outcome::Completed(response) => {
                let language = response.body.language().to_string();
                let display = response.body.as_text(self.pretty_response);
                self.response_editor.update(cx, |editor, cx| {
                    editor.set_highlighter(language, cx);
                    editor.set_value(display, window, cx);
                });
                ExecutionState::Completed(response)
            }
            Outcome::Failed(error) => ExecutionState::Failed(error),
            Outcome::Pending | Outcome::Interrupted => ExecutionState::Idle,
        };
        cx.notify();
    }

    pub fn tab_title(&self, cx: &App) -> SharedString {
        if self.name != "Untitled Request" && !self.name.trim().is_empty() {
            return self.name.clone().into();
        }
        let url = self.url_input.read(cx).value().to_string();
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return "Untitled".into();
        }
        let clean = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed);
        clean.to_string().into()
    }

    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Cancel any previous in-flight request before launching a new one.
        self.cancel(cx);

        let spec = self.build_request_spec(cx);
        let store = cx
            .try_global::<StorageGlobal>()
            .map(|global| global.0.clone());
        let execution_id = Uuid::new_v4();
        if let Some(store) = &store {
            if let Ok(preferences) = store.preferences() {
                if let Err(error) = store.prune_history(preferences.retention_days) {
                    eprintln!("Could not expire history: {error}");
                }
            }
        }
        self.history_notice = None;
        self.current_execution =
            store
                .as_ref()
                .and_then(|store| match store.begin_execution(execution_id, &spec) {
                    Ok(()) => Some(execution_id),
                    Err(error) => {
                        self.history_notice =
                            Some(format!("Could not record request history: {error}").into());
                        None
                    }
                });
        let engine = cx.global::<HttpEngineGlobal>().engine.clone();
        let (handle, rx) = engine.execute(spec);

        self.request_generation = self.request_generation.wrapping_add(1);
        let generation = self.request_generation;
        self.copied_notice = false;
        self.export_notice = None;
        self.execution = ExecutionState::InFlight {
            started_at: Instant::now(),
            handle,
        };
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let outcome = match rx.await {
                Ok(Ok(response)) => Outcome::Completed(response),
                Ok(Err(error)) => Outcome::Failed(error),
                Err(_) => Outcome::Failed(HttpError::Cancelled),
            };
            let history_error = store.and_then(|store| {
                store
                    .finish_execution(execution_id, &outcome)
                    .err()
                    .map(|error| error.to_string())
            });
            let _ = this.update_in(cx, |tab, window, cx| {
                if tab.request_generation != generation {
                    return;
                }
                if let Some(error) = history_error {
                    tab.history_notice =
                        Some(format!("Could not record response history: {error}").into());
                    tab.current_execution = None;
                }
                if let Some(id) = tab.current_execution.take() {
                    tab.last_execution = Some(id);
                }
                tab.apply_outcome(outcome, window, cx);
            });
        })
        .detach();
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if let ExecutionState::InFlight { handle, .. } = &self.execution {
            handle.cancel();
            if let (Some(id), Some(storage)) =
                (self.current_execution, cx.try_global::<StorageGlobal>())
            {
                if let Err(error) = storage
                    .0
                    .finish_execution(id, &Outcome::Failed(HttpError::Cancelled))
                {
                    self.history_notice =
                        Some(format!("Could not record cancellation: {error}").into());
                    self.current_execution = None;
                }
            }
            if let Some(id) = self.current_execution.take() {
                self.last_execution = Some(id);
            }
            self.request_generation = self.request_generation.wrapping_add(1);
            self.execution = ExecutionState::Failed(HttpError::Cancelled);
            cx.notify();
        }
    }

    pub fn set_pretty_response(
        &mut self,
        pretty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pretty_response == pretty {
            return;
        }
        self.pretty_response = pretty;
        if let ExecutionState::Completed(resp) = &self.execution {
            let text = resp.body.as_text(self.pretty_response);
            self.response_editor.update(cx, |editor, cx| {
                editor.set_value(text, window, cx);
            });
        }
        cx.notify();
    }

    pub fn export_response_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ExecutionState::Completed(response) = &self.execution else {
            return;
        };
        let bytes = response.body.to_bytes();
        let name = if response.body.is_binary() {
            "response.bin"
        } else {
            "response.txt"
        };
        let directory = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let receiver = cx.prompt_for_new_path(&directory, Some(name));
        cx.spawn_in(window, async move |this, cx| {
            let result = match receiver.await {
                Ok(Ok(Some(path))) => std::fs::write(path, bytes)
                    .map(|_| "Response saved".to_string())
                    .unwrap_or_else(|error| format!("Could not save response: {error}")),
                Ok(Err(error)) => format!("Could not open save dialog: {error}"),
                _ => return,
            };
            let _ = this.update_in(cx, |tab, _, cx| {
                tab.export_notice = Some(result.into());
                cx.notify();
            });
        })
        .detach();
    }

    pub fn copy_response_body(&mut self, cx: &mut Context<Self>) {
        if let ExecutionState::Completed(resp) = &self.execution {
            let text = resp.body.as_text(self.pretty_response);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.copied_notice = true;
            cx.notify();
        }
    }
}
