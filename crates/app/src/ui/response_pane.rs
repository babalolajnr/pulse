use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Editor;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use pulse_core::{format_bytes, format_duration};

use crate::state::request_tab::{ExecutionState, RequestTabState};
use crate::ui::theme_helpers::{neo_border_color, neo_shadow, status_color};

/// Render the Response Inspector Pane: status metrics, Pretty/Raw body viewer, and headers table.
pub fn render_response_pane<V: 'static>(
    tab_entity: Entity<RequestTabState>,
    cx: &Context<V>,
) -> impl IntoElement {
    let border_color = cx.theme().border;
    let bg = cx.theme().background;
    let secondary_bg = cx.theme().secondary;
    let fg = cx.theme().foreground;
    let muted_fg = cx.theme().muted_foreground;
    let danger_color = cx.theme().danger;

    let tab = tab_entity.read(cx);
    let response_editor = tab.response_editor.clone();
    let active_tab = tab.active_response_tab;
    let pretty_response = tab.pretty_response;
    let copied_notice = tab.copied_notice;
    let export_notice = tab.export_notice.clone();

    match &tab.execution {
        ExecutionState::Idle => {
            v_flex()
                .size_full()
                .bg(bg)
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    div()
                        .size(px(44.))
                        .rounded_none()
                        .border_1()
                        .border_color(neo_border_color(cx.theme()))
                        .bg(cx.theme().primary)
                        .text_color(cx.theme().primary_foreground)
                        .shadow(neo_shadow(cx.theme()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::Globe).with_size(px(22.))),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(fg)
                        .child("Ready to send a request"),
                )
                .child(div().text_sm().text_color(muted_fg).child(
                    "Enter a URL and press Send (Ctrl/Cmd + Enter) to inspect the response.",
                ))
                .into_any_element()
        }

        ExecutionState::InFlight { started_at, .. } => {
            let elapsed_ms = started_at.elapsed().as_millis();
            let tab_for_cancel = tab_entity.clone();
            v_flex()
                .size_full()
                .bg(bg)
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    div()
                        .size(px(44.))
                        .rounded_none()
                        .border_1()
                        .border_color(neo_border_color(cx.theme()))
                        .bg(cx.theme().primary)
                        .text_color(cx.theme().primary_foreground)
                        .shadow(neo_shadow(cx.theme()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::LoaderCircle).with_size(px(22.))),
                )
                .child(div().text_sm().font_medium().text_color(fg).child(format!(
                    "Sending request… ({})",
                    format_duration(elapsed_ms)
                )))
                .child(
                    Button::new("response-cancel-btn")
                        .danger()
                        .small()
                        .icon(IconName::Close)
                        .label("Cancel Request (Esc)")
                        .on_click(move |_, _: &mut Window, cx: &mut App| {
                            tab_for_cancel.update(cx, |tab, cx| tab.cancel(cx));
                        }),
                )
                .into_any_element()
        }

        ExecutionState::Failed(err) => {
            let err_message = err.to_string();
            let tab_for_retry = tab_entity.clone();
            v_flex()
                .size_full()
                .bg(bg)
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    v_flex()
                        .max_w(px(520.))
                        .w_full()
                        .p_4()
                        .gap_3()
                        .rounded_none()
                        .border_1()
                        .border_color(danger_color)
                        .bg(danger_color.opacity(0.1))
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Icon::new(IconName::CircleX)
                                        .with_size(px(16.))
                                        .text_color(danger_color),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(danger_color)
                                        .child("Request Failed"),
                                ),
                        )
                        .child(div().text_sm().text_color(fg).child(err_message))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("retry-request-btn")
                                    .primary()
                                    .small()
                                    .label("Retry")
                                    .on_click(move |_, window: &mut Window, cx: &mut App| {
                                        tab_for_retry.update(cx, |tab, cx| tab.send(window, cx));
                                    }),
                            ),
                        ),
                )
                .into_any_element()
        }

        ExecutionState::Completed(resp) => {
            let status = resp.status;
            let status_label = if resp.status_text.is_empty() {
                format!("{status}")
            } else {
                format!("{status} {}", resp.status_text)
            };
            let badge_color = status_color(status, cx.theme());
            let duration_label = format_duration(resp.elapsed_ms);
            let size_label = format_bytes(resp.size_bytes);
            let header_count = resp.headers.len();
            let headers = resp.headers.clone();
            let is_binary = resp.body.is_binary();

            let tab_for_subtab = tab_entity.clone();
            let tab_for_pretty = tab_entity.clone();
            let tab_for_copy = tab_entity.clone();
            let tab_for_export = tab_entity.clone();

            v_flex()
                .size_full()
                .overflow_hidden()
                .bg(bg)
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
                                .child("RESPONSE"),
                        )
                        .child(
                            h_flex().gap_1().child(
                                Button::new("export-response")
                                    .ghost()
                                    .xsmall()
                                    .label("Save body…")
                                    .on_click(move |_, window: &mut Window, cx: &mut App| {
                                        tab_for_export.update(cx, |tab, cx| {
                                            tab.export_response_body(window, cx)
                                        });
                                    }),
                            ),
                        ),
                )
                .when_some(export_notice, |element, notice| {
                    element.child(
                        div()
                            .px_3()
                            .py_1()
                            .text_xs()
                            .text_color(muted_fg)
                            .child(notice),
                    )
                })
                .child(
                    // Metrics strip: Status pill, latency, payload size, Copy button
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_2()
                        .gap_3()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(border_color)
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_none()
                                        .border_1()
                                        .border_color(badge_color)
                                        .bg(badge_color.opacity(0.16))
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(badge_color)
                                        .child(status_label),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_none()
                                        .border_1()
                                        .border_color(border_color)
                                        .bg(secondary_bg)
                                        .text_xs()
                                        .font_medium()
                                        .text_color(fg)
                                        .child(duration_label),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_none()
                                        .border_1()
                                        .border_color(border_color)
                                        .bg(secondary_bg)
                                        .text_xs()
                                        .font_medium()
                                        .text_color(fg)
                                        .child(size_label),
                                ),
                        )
                        .child(
                            Button::new("copy-response-body")
                                .ghost()
                                .xsmall()
                                .icon(if copied_notice {
                                    IconName::Check
                                } else {
                                    IconName::Copy
                                })
                                .tooltip(if copied_notice {
                                    "Copied"
                                } else {
                                    "Copy response body"
                                })
                                .on_click(move |_, _: &mut Window, cx: &mut App| {
                                    tab_for_copy.update(cx, |tab, cx| tab.copy_response_body(cx));
                                }),
                        ),
                )
                .child(
                    // Response sub-tabs (Body | Headers) + Pretty/Raw toggle
                    h_flex()
                        .w_full()
                        .px_3()
                        .items_center()
                        .justify_between()
                        .child(
                            TabBar::new("response-sub-tabs")
                                .underline()
                                .small()
                                .selected_index(active_tab)
                                .on_click(move |index, _, cx| {
                                    tab_for_subtab.update(cx, |tab, cx| {
                                        tab.active_response_tab = *index;
                                        cx.notify();
                                    });
                                })
                                .child(Tab::new().label("Body"))
                                .child(Tab::new().label(format!("Headers ({header_count})"))),
                        )
                        .child(if active_tab == 0 && !is_binary {
                            TabBar::new("response-pretty-raw")
                                .segmented()
                                .xsmall()
                                .selected_index(if pretty_response { 0 } else { 1 })
                                .on_click(move |idx, window, cx| {
                                    let pretty = *idx == 0;
                                    tab_for_pretty.update(cx, |tab, cx| {
                                        tab.set_pretty_response(pretty, window, cx);
                                    });
                                })
                                .child(Tab::new().label("Pretty"))
                                .child(Tab::new().label("Raw"))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(if active_tab == 0 {
                            Editor::new(&response_editor)
                                .readonly(true)
                                .bordered(false)
                                .size_full()
                                .into_any_element()
                        } else {
                            // Response headers table
                            v_flex()
                                .size_full()
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .px_3()
                                        .py_1p5()
                                        .gap_3()
                                        .bg(secondary_bg)
                                        .border_b_1()
                                        .border_color(border_color)
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(muted_fg)
                                        .child(div().w(px(136.)).flex_shrink_0().child("HEADER"))
                                        .child(div().flex_1().child("VALUE"))
                                        .child(div().w(px(28.))),
                                )
                                .child(
                                    div()
                                        .id("response-headers-scroll")
                                        .flex_1()
                                        .overflow_y_scroll()
                                        .child(v_flex().w_full().children(
                                            headers.into_iter().enumerate().map(
                                                move |(ix, (key, val))| {
                                                    let copy_pair = format!("{key}: {val}");
                                                    h_flex()
                                                    .w_full()
                                                    .px_3()
                                                    .py_1p5()
                                                    .gap_3()
                                                    .items_center()
                                                    .border_b_1()
                                                    .border_color(border_color)
                                                    .text_xs()
                                                    .child(
                                                        div()
                                                            .w(px(220.))
                                                            .flex_shrink_0()
                                                            .font_semibold()
                                                            .text_color(fg)
                                                            .truncate()
                                                            .child(key),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_color(muted_fg)
                                                            .truncate()
                                                            .child(val),
                                                    )
                                                    .child(
                                                        Button::new(("copy-hdr", ix))
                                                            .ghost()
                                                            .xsmall()
                                                            .icon(IconName::Copy)
                                                            .on_click(
                                                                move |_,
                                                                      _: &mut Window,
                                                                      cx: &mut App| {
                                                                    cx.write_to_clipboard(
                                                                        ClipboardItem::new_string(
                                                                            copy_pair.clone(),
                                                                        ),
                                                                    );
                                                                },
                                                            ),
                                                    )
                                                },
                                            ),
                                        )),
                                )
                                .into_any_element()
                        }),
                )
                .into_any_element()
        }
    }
}
