use std::time::Duration;

use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use pulse_app::actions::register_keybindings;
use pulse_app::state::HttpEngineGlobal;
use pulse_app::state::request_tab::{BodyMode, ExecutionState, KvTableKind};
use pulse_app::ui::{SplitOrientation, WorkspaceView};
use pulse_core::{HttpEngine, HttpMethod};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn init_test_app(cx: &mut TestAppContext) -> HttpEngine {
    let engine = HttpEngine::new().expect("failed to init HttpEngine");
    let engine_clone = engine.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
        cx.set_global(HttpEngineGlobal {
            engine: engine_clone,
        });
    });
    engine
}

fn open_workspace(cx: &mut TestAppContext) -> (Entity<WorkspaceView>, &mut VisualTestContext) {
    let mut workspace_entity: Option<Entity<WorkspaceView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| WorkspaceView::new(window, cx));
        workspace_entity = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    let workspace = workspace_entity.expect("workspace created");
    visual_cx.run_until_parked();
    (workspace, visual_cx)
}

#[gpui_kit::test]
fn test_workspace_tabs_and_split_layout(cx: &mut TestAppContext) {
    init_test_app(cx);
    let (workspace, cx) = open_workspace(cx);

    cx.update(|window, cx| {
        workspace.update(cx, |ws, cx| {
            assert_eq!(ws.tabs.len(), 1);
            assert_eq!(ws.active_tab_index, 0);
            assert_eq!(ws.split_orientation, SplitOrientation::Horizontal);

            ws.add_tab(window, cx);
            assert_eq!(ws.tabs.len(), 2);
            assert_eq!(ws.active_tab_index, 1);

            ws.select_tab(0, cx);
            assert_eq!(ws.active_tab_index, 0);

            ws.close_tab(1, cx);
            assert_eq!(ws.tabs.len(), 1);
            assert_eq!(ws.active_tab_index, 0);

            // Closing the last remaining tab is a safe no-op.
            ws.close_tab(0, cx);
            assert_eq!(ws.tabs.len(), 1);

            ws.toggle_split(cx);
            assert_eq!(ws.split_orientation, SplitOrientation::Vertical);
        });
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn test_url_params_bidirectional_sync_and_json_format(cx: &mut TestAppContext) {
    init_test_app(cx);
    let (workspace, cx) = open_workspace(cx);

    cx.update(|window, cx| {
        let tab = workspace.read(cx).active_tab();

        tab.update(cx, |tab, cx| {
            tab.set_url("https://api.example.com/search?q=rust&page=2", window, cx);
            assert_eq!(tab.active_param_count(cx), 2);
            assert_eq!(tab.params[0].key_input.read(cx).value(), "q");
            assert_eq!(tab.params[0].value_input.read(cx).value(), "rust");
            assert_eq!(tab.params[1].key_input.read(cx).value(), "page");
            assert_eq!(tab.params[1].value_input.read(cx).value(), "2");

            // Disabling the first query param updates the URL while keeping the row.
            tab.toggle_kv_row(KvTableKind::Params, 0, false, window, cx);
            assert_eq!(
                tab.url_input.read(cx).value(),
                "https://api.example.com/search?page=2"
            );
            assert_eq!(tab.active_param_count(cx), 1);

            // Format valid JSON body.
            tab.set_body_mode(BodyMode::Json, window, cx);
            tab.body_editor.update(cx, |ed, cx| {
                ed.set_value(r#"{"name":"pulse","fast":true}"#, window, cx);
            });
            tab.format_body(window, cx);
            assert!(tab.format_error.is_none());
            assert!(
                tab.body_editor
                    .read(cx)
                    .value()
                    .contains("\n  \"name\": \"pulse\"")
            );

            // Invalid JSON surfaces a clean inline error without crashing.
            tab.body_editor.update(cx, |ed, cx| {
                ed.set_value("{invalid", window, cx);
            });
            tab.format_body(window, cx);
            assert!(tab.format_error.is_some());
        });

        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
async fn test_end_to_end_http_send_updates_response_view(cx: &mut TestAppContext) {
    use pulse_app::state::storage::{Outcome, StorageGlobal, Store};
    use pulse_core::HttpError;
    let engine = init_test_app(cx);
    let directory =
        std::env::temp_dir().join(format!("pulse-http-history-{}", uuid::Uuid::new_v4()));
    let store = Store::open(directory.clone(), engine.runtime_handle()).unwrap();
    cx.update(|cx| cx.set_global(StorageGlobal(store.clone())));
    let rt = engine.runtime_handle();

    let (base_url, server_task) = rt.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let body = r#"{"status":"ok","client":"pulse"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Engine: gpui\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        (format!("http://{addr}"), handle)
    });

    let (workspace, cx) = open_workspace(cx);

    let tab = cx.update(|window, cx| {
        let tab = workspace.read(cx).active_tab();
        tab.update(cx, |tab, cx| {
            tab.set_method(HttpMethod::Post, window, cx);
            tab.set_url(format!("{base_url}/ping"), window, cx);
            tab.set_body_mode(BodyMode::Json, window, cx);
            tab.body_editor.update(cx, |ed, cx| {
                ed.set_value(r#"{"hello":"world"}"#, window, cx);
            });
            tab.send(window, cx);
            assert!(tab.execution.is_in_flight());
        });
        window.draw(cx).clear(cx);
        tab
    });

    // Poll until the background Tokio HTTP response arrives back on GPUI's foreground executor.
    let mut completed = false;
    for _ in 0..100 {
        cx.run_until_parked();
        let is_done = cx.read(|cx| matches!(tab.read(cx).execution, ExecutionState::Completed(_)));
        if is_done {
            completed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(completed, "HTTP response did not arrive in time");

    let captured_req = rt.block_on(server_task).unwrap();
    assert!(captured_req.starts_with("POST /ping HTTP/1.1"));

    cx.update(|window, cx| {
        tab.update(cx, |tab, cx| {
            match &tab.execution {
                ExecutionState::Completed(resp) => {
                    assert_eq!(resp.status, 200);
                    assert_eq!(resp.header_value("x-engine"), Some("gpui"));
                }
                _ => panic!("expected Completed state"),
            }

            // Pretty JSON is shown by default.
            let pretty_val = tab.response_editor.read(cx).value().to_string();
            assert!(pretty_val.contains("\n  \"client\": \"pulse\""));

            // Switching to Raw displays compact JSON.
            tab.set_pretty_response(false, window, cx);
            let raw_val = tab.response_editor.read(cx).value().to_string();
            assert_eq!(raw_val, r#"{"status":"ok","client":"pulse"}"#);
        });
        window.draw(cx).clear(cx);
    });
    let history = store.history("/ping", 0).unwrap();
    assert_eq!(history.len(), 1);
    let recorded = store.history_entry(history[0].id).unwrap().unwrap();
    assert_eq!(recorded.request.method, HttpMethod::Post);
    assert!(
        matches!(recorded.outcome, Outcome::Completed(response) if response.status == 200 && response.body.as_text(false).contains("pulse"))
    );
    // The UI cancellation path records the independent second execution, even if its
    // background result arrives after a newer request or a closed tab.
    cx.update(|window, cx| {
        tab.update(cx, |tab, cx| {
            tab.send(window, cx);
            tab.cancel(cx);
        })
    });
    cx.run_until_parked();
    let history = store.history("/ping", 0).unwrap();
    assert_eq!(history.len(), 2);
    assert!(history.iter().any(|entry| matches!(
        store.history_entry(entry.id).unwrap().unwrap().outcome,
        Outcome::Failed(HttpError::Cancelled)
    )));
    #[cfg(unix)]
    std::fs::remove_dir_all(directory).unwrap();
}

#[gpui_kit::test]
fn test_saved_draft_and_response_restore_with_theme(cx: &mut TestAppContext) {
    use gpui_kit::component::Theme;
    use pulse_app::state::storage::{
        Outcome, Preferences, RequestDraft, SessionSnapshot, StorageGlobal, Store, TabSnapshot,
    };
    use pulse_app::ui::themes::ThemeCatalog;
    use pulse_core::{
        HttpRequestSpec, HttpResponseData, RawBodyKind, RequestBody, ResponseBodyData,
    };
    use uuid::Uuid;

    let engine = init_test_app(cx);
    let directory = std::env::temp_dir().join(format!("pulse-ui-test-{}", Uuid::new_v4()));
    let store = Store::open(directory.clone(), engine.runtime_handle()).unwrap();
    store
        .save_preferences(&Preferences {
            theme: "pulse-dark".into(),
            ..Default::default()
        })
        .unwrap();
    let mut spec = HttpRequestSpec::new("Unfinished request");
    spec.url = "https://example.test/draft?active=true".into();
    spec.method = HttpMethod::Post;
    spec.body = RequestBody::Raw {
        kind: RawBodyKind::Json,
        content: "{\"restored\":true}".into(),
    };
    let draft = RequestDraft::from_spec(spec.clone());
    let response_id = Uuid::new_v4();
    store.begin_execution(response_id, &spec).unwrap();
    store
        .finish_execution(
            response_id,
            &Outcome::Completed(HttpResponseData {
                status: 201,
                status_text: "Created".into(),
                version: "HTTP/1.1".into(),
                final_url: spec.url.clone(),
                headers: vec![],
                raw_headers: vec![],
                body: ResponseBodyData::Text {
                    raw: "ok".into(),
                    pretty: None,
                    language: "plaintext".into(),
                },
                size_bytes: 2,
                elapsed_ms: 13,
            }),
        )
        .unwrap();
    store
        .save_session(&SessionSnapshot {
            version: 1,
            active_tab: 0,
            vertical_split: true,
            sidebar_open: true,
            navigation: "open".into(),
            selected_item: None,
            selected_item_is_folder: false,
            collapsed_folders: vec![],
            horizontal_sizes: vec![],
            vertical_sizes: vec![],
            tabs: vec![TabSnapshot {
                id: spec.id,
                source: None,
                draft,
                last_execution: Some(response_id),
                active_request_tab: 2,
                active_response_tab: 0,
                pretty_response: true,
            }],
        })
        .unwrap();
    cx.update(|cx| cx.set_global(StorageGlobal(store.clone())));
    let (workspace, visual) = open_workspace(cx);
    visual.update(|window, cx| {
        assert_eq!(Theme::global(cx).theme_name().as_ref(), "Pulse Dark");
        assert_eq!(workspace.read(cx).split_orientation, SplitOrientation::Vertical);
        let tab = workspace.read(cx).active_tab();
        assert!(matches!(tab.read(cx).execution, ExecutionState::Completed(_)));
        assert_eq!(tab.read(cx).body_editor.read(cx).value(), "{\"restored\":true}");
        assert_eq!(tab.read(cx).response_editor.read(cx).value(), "ok");
        tab.update(cx, |tab, cx| tab.set_url("https://example.test/changed", window, cx));
        // Theme files must validate before they can change the workspace.
        let mut catalog = ThemeCatalog::new(cx, Some(&directory));
        for entry in catalog.entries.iter().filter(|entry| entry.source.is_none()) {
            assert_eq!(entry.config.radius, Some(0), "{} radius", entry.id);
            assert_eq!(entry.config.radius_lg, Some(0), "{} radius_lg", entry.id);
            assert_eq!(
                entry.config.window_radius,
                Some(0),
                "{} window_radius",
                entry.id
            );
            assert_eq!(entry.config.shadow, Some(false), "{} shadow", entry.id);
        }
        let invalid = directory.join("invalid.json");
        std::fs::write(&invalid, r#"{"themes":[{"name":"Broken","mode":"dark","colors":{"background":"not-a-color"}}]}"#).unwrap();
        assert!(catalog.import(&invalid, &directory).is_err());
        let valid = directory.join("valid.json");
        std::fs::write(&valid, r##"{"name":"Fixture","themes":[{"name":"Test Violet","mode":"dark","colors":{"background":"#20152d","foreground":"#f5e9ff","primary.background":"#c2a4fa","primary.foreground":"#21152e"}}]}"##).unwrap();
        let id = catalog.import(&valid, &directory).unwrap();
        catalog.apply(&id, window, cx);
        assert_eq!(Theme::global(cx).theme_name().as_ref(), "Test Violet");
        let reloaded = ThemeCatalog::new(cx, Some(&directory));
        assert!(reloaded.contains(&id));
        catalog.remove(&id).unwrap();
        catalog.apply(&id, window, cx);
        assert_ne!(Theme::global(cx).theme_name().as_ref(), "Test Violet");
        assert_eq!(tab.read(cx).url_input.read(cx).value(), "https://example.test/changed");
        window.draw(cx).clear(cx);
    });
    visual.run_until_parked();
    assert_eq!(
        store.session().unwrap().unwrap().tabs[0].draft.spec.url,
        "https://example.test/changed"
    );
    visual.update(|window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.render_frame(cx);
        window.click("toggle-theme", cx);
        window.click("theme-dawn", cx);
        assert_eq!(Theme::global(cx).theme_name().as_ref(), "Dawn");
        window.click("apply-theme", cx);
    });
    visual.run_until_parked();
    let preferences = store.preferences().unwrap();
    assert_eq!(preferences.theme, "dawn");
    visual.update(|window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.render_frame(cx);
        window.click("save-request", cx);
        window.click("submit-form", cx);
    });
    visual.run_until_parked();
    let saved = store.collections(&preferences).unwrap();
    assert_eq!(saved.requests.len(), 1);
    assert_eq!(
        saved.requests[0].draft.spec.url,
        "https://example.test/changed"
    );
    let saved_id = saved.requests[0].id;
    visual.update(|window, cx| {
        let tab = workspace.read(cx).active_tab();
        assert_eq!(tab.read(cx).source, Some(saved_id));
        tab.update(cx, |tab, cx| {
            tab.set_url("https://example.test/later", window, cx)
        });
    });
    visual.run_until_parked();
    assert_eq!(
        store
            .collections(&preferences)
            .unwrap()
            .request(saved_id)
            .unwrap()
            .draft
            .spec
            .url,
        "https://example.test/changed"
    );
    visual.update(|window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.render_frame(cx);
        window.click("save-request", cx);
    });
    visual.run_until_parked();
    assert_eq!(
        store
            .collections(&preferences)
            .unwrap()
            .request(saved_id)
            .unwrap()
            .draft
            .spec
            .url,
        "https://example.test/later"
    );
    // The test app still owns a database handle; Unix permits removing open files.
    #[cfg(unix)]
    std::fs::remove_dir_all(&directory).unwrap();
}
