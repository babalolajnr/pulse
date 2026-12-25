//! Opt-in captures of the actual desktop scene for visual review.
use gpui_kit::{
    AppContext as _, Bounds, HeadlessAppContext, WindowBounds, WindowOptions,
    assets::Assets,
    platform::{current_headless_renderer, current_platform},
    px, size,
    test::TestWindowExt as _,
};
use pulse_app::{
    state::{
        HttpEngineGlobal,
        storage::{
            Collections, Outcome, Preferences, RequestDraft, SavedRequest, SessionSnapshot,
            StorageGlobal, Store, TabSnapshot,
        },
    },
    ui::{WorkspaceView, themes::ThemeCatalog},
};
use pulse_core::{
    HttpEngine, HttpMethod, HttpRequestSpec, HttpResponseData, RawBodyKind, RequestBody,
    ResponseBodyData,
};
use std::{
    future::Future as _,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};
use uuid::Uuid;

#[test]
#[ignore = "requires the platform offscreen GPU renderer; set PULSE_UI_CAPTURE_DIR to save design captures"]
fn render_workspace_in_built_in_themes() {
    let capture_dir = std::env::var_os("PULSE_UI_CAPTURE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&capture_dir).unwrap();
    let data = capture_dir.join(format!("fixture-{}", Uuid::new_v4()));
    let engine = HttpEngine::new().unwrap();
    let store = Store::open(data.clone(), engine.runtime_handle()).unwrap();
    let prefs = Preferences {
        theme: "pulse-dark".into(),
        ..Default::default()
    };
    store.save_preferences(&prefs).unwrap();
    let mut collections = Collections::default();
    let collection = collections.add_folder("Acme API".into(), None);
    let folder = collections.add_folder("Accounts".into(), Some(collection));
    let mut request = HttpRequestSpec::new("List accounts");
    request.url = "https://api.example.test/v1/accounts?limit=20".into();
    request.params = pulse_core::parse_query_params(&request.url);
    let draft = RequestDraft::from_spec(request.clone());
    collections.requests.push(SavedRequest {
        id: request.id,
        folder,
        draft: draft.clone(),
    });
    let mut second = HttpRequestSpec::new("Create account");
    second.method = HttpMethod::Post;
    second.url = "https://api.example.test/v1/accounts".into();
    second.body = RequestBody::Raw {
        kind: RawBodyKind::Json,
        content: "{\"name\":\"Studio North\"}".into(),
    };
    let second_draft = RequestDraft::from_spec(second.clone());
    collections.requests.push(SavedRequest {
        id: second.id,
        folder,
        draft: second_draft.clone(),
    });
    store.save_collections(&prefs, &collections).unwrap();
    let response_id = Uuid::new_v4();
    store.begin_execution(response_id, &request).unwrap();
    let raw = r#"{"data":[{"id":"acc_102","name":"Studio North","active":true},{"id":"acc_103","name":"Fieldwork","active":true}],"total":2}"#;
    store
        .finish_execution(
            response_id,
            &Outcome::Completed(HttpResponseData {
                status: 200,
                status_text: "OK".into(),
                version: "HTTP/1.1".into(),
                final_url: request.url.clone(),
                headers: vec![("content-type".into(), "application/json".into())],
                raw_headers: vec![],
                body: ResponseBodyData::Text {
                    raw: raw.into(),
                    pretty: Some(pulse_core::prettify_json(raw).unwrap()),
                    language: "json".into(),
                },
                size_bytes: raw.len(),
                elapsed_ms: 187,
            }),
        )
        .unwrap();
    store
        .save_session(&SessionSnapshot {
            version: 1,
            active_tab: 0,
            vertical_split: false,
            sidebar_open: true,
            navigation: "collections".into(),
            selected_item: Some(request.id),
            selected_item_is_folder: false,
            collapsed_folders: vec![],
            horizontal_sizes: vec![],
            vertical_sizes: vec![],
            tabs: vec![
                TabSnapshot {
                    id: Uuid::new_v4(),
                    source: Some(request.id),
                    draft,
                    last_execution: Some(response_id),
                    active_request_tab: 0,
                    active_response_tab: 0,
                    pretty_response: true,
                },
                TabSnapshot {
                    id: Uuid::new_v4(),
                    source: Some(second.id),
                    draft: second_draft,
                    last_execution: None,
                    active_request_tab: 2,
                    active_response_tab: 0,
                    pretty_response: true,
                },
            ],
        })
        .unwrap();
    let mut cx = HeadlessAppContext::with_platform(
        current_platform(true).text_system(),
        Arc::new(Assets),
        current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(HttpEngineGlobal { engine });
        cx.set_global(StorageGlobal(store));
    });
    for (id, width, height) in [
        ("pulse-dark", 1280., 820.),
        ("pulse-light", 1280., 820.),
        ("midnight", 740., 820.),
        ("dawn", 1280., 820.),
    ] {
        let opening = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Default::default(),
                        size: size(px(width), px(height)),
                    })),
                    focus: false,
                    show: false,
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| WorkspaceView::new(window, cx)),
            )
        });
        cx.run_until_parked();
        let mut opening = pin!(opening);
        let Poll::Ready(Ok((handle, _))) = opening
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("workspace failed to open")
        };
        cx.update_window(handle, |_, window, cx| {
            let themes = ThemeCatalog::new(cx, None);
            themes.apply(id, window, cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.viewport_size().width, px(width));
            let send = window.find("send-request");
            let response = window.find("export-response");
            assert!(send.visible());
            assert!(response.visible());
            assert!(send.bounds().right() <= px(width));
            assert!(response.bounds().right() <= px(width));
            if width < 910. {
                assert!(response.bounds().top() > send.bounds().bottom());
            }
        })
        .unwrap();
        let image = cx.capture_screenshot(handle).unwrap();
        image.save(capture_dir.join(format!("{id}.png"))).unwrap();
        cx.update_window(handle, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
    drop(cx);
    std::fs::remove_dir_all(data).unwrap();
}
