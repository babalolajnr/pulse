use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, Input};
use gpui_kit::component::select::Select;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Entity, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};

use crate::state::request_tab::{BodyMode, KvTableKind, RequestTabState};
use crate::ui::kv_editor::render_kv_editor;
use crate::ui::theme_helpers::{neo_border_color, neo_shadow};

/// Render the Request Pane: Method + URL + Send/Cancel bar and Params / Headers / Body tabs.
pub fn render_request_pane<V: 'static>(
    tab_entity: Entity<RequestTabState>,
    cx: &Context<V>,
) -> impl IntoElement {
    let (
        method_select,
        url_input,
        body_editor,
        is_in_flight,
        active_tab,
        body_mode,
        param_count,
        header_count,
        has_body,
        format_error,
    ) = {
        let tab = tab_entity.read(cx);
        (
            tab.method_select.clone(),
            tab.url_input.clone(),
            tab.body_editor.clone(),
            tab.execution.is_in_flight(),
            tab.active_request_tab,
            tab.body_mode,
            tab.active_param_count(cx),
            tab.active_header_count(cx),
            tab.has_body(cx),
            tab.format_error.clone(),
        )
    };

    let border_color = cx.theme().border;
    let secondary_bg = cx.theme().secondary;
    let muted_fg = cx.theme().muted_foreground;
    let danger_color = cx.theme().danger;
    let neo_border = neo_border_color(cx.theme());
    let neo_cta_shadow = neo_shadow(cx.theme());

    let tab_for_send = tab_entity.clone();
    let tab_for_subtab = tab_entity.clone();
    let tab_for_body_mode = tab_entity.clone();
    let tab_for_format = tab_entity.clone();

    let params_label = if param_count > 0 {
        format!("Params ({param_count})")
    } else {
        "Params".to_string()
    };
    let headers_label = if header_count > 0 {
        format!("Headers ({header_count})")
    } else {
        "Headers".to_string()
    };
    let body_label = if has_body {
        "Body •".to_string()
    } else {
        "Body".to_string()
    };

    v_flex()
        .size_full()
        .overflow_hidden()
        .bg(cx.theme().background)
        .child(
            h_flex()
                .w_full()
                .px_3()
                .py_3()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(muted_fg)
                        .child("REQUEST"),
                ),
        )
        .child(
            // Request bar: Method dropdown + URL input + Send/Cancel button
            h_flex()
                .w_full()
                .px_3()
                .pb_3()
                .gap_2()
                .items_center()
                .border_b_1()
                .border_color(border_color)
                .child(
                    div()
                        .w(px(90.))
                        .flex_shrink_0()
                        .child(Select::new(&method_select).accessibility_label("HTTP Method")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&url_input).cleanable(true)),
                )
                .child(if is_in_flight {
                    Button::new("cancel-request")
                        .danger()
                        .icon(IconName::Close)
                        .label("Cancel")
                        .on_click(move |_, _: &mut Window, cx: &mut App| {
                            tab_for_send.update(cx, |tab, cx| tab.cancel(cx));
                        })
                        .into_any_element()
                } else {
                    div()
                        .rounded_none()
                        .border_1()
                        .border_color(neo_border)
                        .shadow(neo_cta_shadow)
                        .child(
                            Button::new("send-request")
                                .primary()
                                .icon(IconName::ArrowRight)
                                .label("Send")
                                .on_click(move |_, window: &mut Window, cx: &mut App| {
                                    tab_for_send.update(cx, |tab, cx| tab.send(window, cx));
                                }),
                        )
                        .into_any_element()
                }),
        )
        .child(
            // Request sub-tab bar (Params | Headers | Body)
            div()
                .w_full()
                .px_3()
                .child(
                    TabBar::new("request-sub-tabs")
                        .underline()
                        .small()
                        .selected_index(active_tab)
                        .on_click(move |index, _, cx| {
                            tab_for_subtab.update(cx, |tab, cx| {
                                tab.active_request_tab = *index;
                                cx.notify();
                            });
                        })
                        .child(Tab::new().label(params_label))
                        .child(Tab::new().label(headers_label))
                        .child(Tab::new().label(body_label)),
                ),
        )
        .child(
            // Sub-tab content
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(match active_tab {
                    0 => render_kv_editor("params-kv", KvTableKind::Params, tab_entity.clone(), cx)
                        .into_any_element(),
                    1 => {
                        render_kv_editor("headers-kv", KvTableKind::Headers, tab_entity.clone(), cx)
                            .into_any_element()
                    }
                    _ => v_flex()
                        .size_full()
                        .overflow_hidden()
                        .child(
                            // Body mode selector + Format JSON toolbar
                            h_flex()
                                .w_full()
                                .px_3()
                                .py_2()
                                .gap_2()
                                .items_center()
                                .justify_between()
                                .bg(secondary_bg)
                                .border_b_1()
                                .border_color(border_color)
                                .child(
                                    TabBar::new("body-mode-tabs")
                                        .segmented()
                                        .xsmall()
                                        .flex_1()
                                        .min_w_0()
                                        .selected_index(body_mode.index())
                                        .on_click(move |idx, window, cx| {
                                            let mode = BodyMode::from_index(*idx);
                                            tab_for_body_mode.update(cx, |tab, cx| {
                                                tab.set_body_mode(mode, window, cx);
                                            });
                                        })
                                        .children(
                                            BodyMode::ALL
                                                .iter()
                                                .map(|m| Tab::new().label(m.label())),
                                        ),
                                )
                                .child(if body_mode == BodyMode::Json {
                                    Button::new("format-json-btn")
                                        .ghost()
                                        .xsmall()
                                        .label("Format JSON")
                                        .on_click(move |_, window, cx| {
                                            tab_for_format.update(cx, |tab, cx| {
                                                tab.format_body(window, cx);
                                            });
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        )
                        .when_some(format_error, |this, err| {
                            this.child(
                                h_flex()
                                    .w_full()
                                    .px_3()
                                    .py_1p5()
                                    .gap_2()
                                    .items_center()
                                    .bg(danger_color.opacity(0.14))
                                    .border_b_1()
                                    .border_color(danger_color)
                                    .text_xs()
                                    .text_color(danger_color)
                                    .child(err),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_hidden()
                                .child(match body_mode {
                                    BodyMode::None => v_flex()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .gap_2()
                                        .text_sm()
                                        .text_color(muted_fg)
                                        .child("This request does not have a body.")
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child("Select a body type to add a payload."),
                                        )
                                        .into_any_element(),
                                    BodyMode::FormUrlEncoded => render_kv_editor(
                                        "form-kv",
                                        KvTableKind::FormFields,
                                        tab_entity.clone(),
                                        cx,
                                    )
                                    .into_any_element(),
                                    _ => Editor::new(&body_editor)
                                        .bordered(false)
                                        .size_full()
                                        .into_any_element(),
                                }),
                        )
                        .into_any_element(),
                }),
        )
}
