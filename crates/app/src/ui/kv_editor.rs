use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::state::request_tab::{KeyValueRowState, KvTableKind, RequestTabState};

/// Render a reusable Key-Value table with enable toggle, key/value inputs, and row deletion.
pub fn render_kv_editor<V: 'static>(
    id_prefix: &'static str,
    kind: KvTableKind,
    tab_entity: Entity<RequestTabState>,
    cx: &Context<V>,
) -> impl IntoElement {
    let tab = tab_entity.read(cx);
    let rows: Vec<(usize, bool, _, _, bool)> = match kind {
        KvTableKind::Params => &tab.params,
        KvTableKind::Headers => &tab.headers,
        KvTableKind::FormFields => &tab.form_fields,
    }
    .iter()
    .enumerate()
    .map(|(ix, row): (usize, &KeyValueRowState)| {
        (
            ix,
            row.enabled,
            row.key_input.clone(),
            row.value_input.clone(),
            row.is_blank(cx),
        )
    })
    .collect();

    let total_rows = rows.len();
    let border_color = cx.theme().border;
    let muted_fg = cx.theme().muted_foreground;
    let header_bg = cx.theme().secondary;

    v_flex()
        .size_full()
        .overflow_hidden()
        .child(
            // Column headers
            h_flex()
                .w_full()
                .px_3()
                .py_2()
                .gap_2()
                .bg(header_bg)
                .border_b_1()
                .border_color(border_color)
                .text_xs()
                .font_medium()
                .text_color(muted_fg)
                .child(div().w(px(24.)).child("✓"))
                .child(div().flex_1().child("Key"))
                .child(div().flex_1().child("Value"))
                .child(div().w(px(28.))),
        )
        .child(
            div()
                .id((id_prefix, 999_999usize))
                .flex_1()
                .overflow_y_scroll()
                .child(v_flex().w_full().children(rows.into_iter().map(
                    move |(idx, enabled, key_input, value_input, is_blank)| {
                        let tab_for_toggle = tab_entity.clone();
                        let tab_for_delete = tab_entity.clone();
                        let is_last_blank = idx + 1 == total_rows && is_blank;

                        h_flex()
                            .w_full()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .items_center()
                            .border_b_1()
                            .border_color(border_color.opacity(0.5))
                            .child(
                                div().w(px(24.)).flex().justify_center().child(
                                    Checkbox::new((id_prefix, idx))
                                        .checked(enabled && !is_last_blank)
                                        .disabled(is_last_blank)
                                        .on_change(move |checked, window, cx| {
                                            tab_for_toggle.update(cx, |tab, cx| {
                                                tab.toggle_kv_row(kind, idx, *checked, window, cx);
                                            });
                                        }),
                                ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&key_input).small()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&value_input).small()),
                            )
                            .child(div().w(px(28.)).flex().justify_center().child(
                                if !is_last_blank {
                                    Button::new((id_prefix, idx + 10_000))
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Delete)
                                        .on_click(move |_, window: &mut Window, cx: &mut App| {
                                            tab_for_delete.update(cx, |tab, cx| {
                                                tab.remove_kv_row(kind, idx, window, cx);
                                            });
                                        })
                                        .into_any_element()
                                } else {
                                    div().w(px(24.)).into_any_element()
                                },
                            ))
                    },
                ))),
        )
}
