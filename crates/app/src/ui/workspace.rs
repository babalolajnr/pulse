use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, Theme, ThemeMode, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div, px,
};

use crate::actions::{
    CancelRequest, CloseRequestTab, FocusUrlBar, FormatRequestBody, NewRequestTab, SendRequest,
    ToggleSplitOrientation, ToggleTheme,
};
use crate::state::request_tab::RequestTabState;
use crate::ui::request_pane::render_request_pane;
use crate::ui::response_pane::render_response_pane;
use crate::ui::theme_helpers::method_color;

/// Split orientation between the Request composer and Response inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Root GPUI view hosting multi-tab API requests, theme toggle, split layout, and global shortcuts.
pub struct WorkspaceView {
    pub tabs: Vec<Entity<RequestTabState>>,
    pub active_tab_index: usize,
    pub split_orientation: SplitOrientation,
    focus_handle: FocusHandle,
}

impl WorkspaceView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_tab = cx.new(|cx| RequestTabState::new("", window, cx));
        Self {
            tabs: vec![initial_tab],
            active_tab_index: 0,
            split_orientation: SplitOrientation::Horizontal,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn active_tab(&self) -> Entity<RequestTabState> {
        self.tabs[self.active_tab_index].clone()
    }

    pub fn add_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<RequestTabState> {
        let tab = cx.new(|cx| RequestTabState::new("", window, cx));
        self.tabs.push(tab.clone());
        self.active_tab_index = self.tabs.len() - 1;
        tab.update(cx, |tab, cx| tab.focus_url(window, cx));
        cx.notify();
        tab
    }

    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return;
        }
        self.tabs[index].update(cx, |tab, cx| tab.cancel(cx));
        self.tabs.remove(index);
        if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        } else if self.active_tab_index > index {
            self.active_tab_index -= 1;
        }
        cx.notify();
    }

    pub fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab_index = index;
            cx.notify();
        }
    }

    pub fn toggle_split(&mut self, cx: &mut Context<Self>) {
        self.split_orientation = match self.split_orientation {
            SplitOrientation::Horizontal => SplitOrientation::Vertical,
            SplitOrientation::Vertical => SplitOrientation::Horizontal,
        };
        cx.notify();
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_mode = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(next_mode, Some(window), cx);
        cx.notify();
    }

    fn on_send(&mut self, _: &SendRequest, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        tab.update(cx, |tab, cx| tab.send(window, cx));
    }

    fn on_cancel(&mut self, _: &CancelRequest, _: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        tab.update(cx, |tab, cx| tab.cancel(cx));
    }

    fn on_new_tab(&mut self, _: &NewRequestTab, window: &mut Window, cx: &mut Context<Self>) {
        self.add_tab(window, cx);
    }

    fn on_close_tab(&mut self, _: &CloseRequestTab, _: &mut Window, cx: &mut Context<Self>) {
        let idx = self.active_tab_index;
        self.close_tab(idx, cx);
    }

    fn on_focus_url(&mut self, _: &FocusUrlBar, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        tab.update(cx, |tab, cx| tab.focus_url(window, cx));
    }

    fn on_format_body(
        &mut self,
        _: &FormatRequestBody,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.active_tab();
        tab.update(cx, |tab, cx| tab.format_body(window, cx));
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
}

impl Focusable for WorkspaceView {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_tab = self.active_tab();
        let tab_count = self.tabs.len();
        let is_dark = cx.theme().is_dark();
        let border_color = cx.theme().border;
        let bg = cx.theme().background;
        let fg = cx.theme().foreground;
        let tab_bar_bg = cx.theme().tab_bar;

        let tab_items: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab_entity)| {
                let tab = tab_entity.read(cx);
                let method = tab.method;
                let title = tab.tab_title(cx);
                let mut item = Tab::new()
                    .prefix(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(method_color(method))
                            .child(method.as_str()),
                    )
                    .label(title);

                if tab_count > 1 {
                    item = item.suffix(
                        Button::new(("close-tab", index))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_tab(index, cx);
                            })),
                    );
                }
                item
            })
            .collect();

        let request_view = render_request_pane(active_tab.clone(), cx);
        let response_view = render_response_pane(active_tab, cx);

        let split_body = match self.split_orientation {
            SplitOrientation::Horizontal => h_resizable("pulse-split-h")
                .child(
                    resizable_panel()
                        .size_range(px(320.)..gpui_kit::Pixels::MAX)
                        .child(request_view),
                )
                .child(
                    resizable_panel()
                        .size_range(px(320.)..gpui_kit::Pixels::MAX)
                        .child(response_view),
                )
                .into_any_element(),
            SplitOrientation::Vertical => v_resizable("pulse-split-v")
                .child(
                    resizable_panel()
                        .size_range(px(220.)..gpui_kit::Pixels::MAX)
                        .child(request_view),
                )
                .child(
                    resizable_panel()
                        .size_range(px(220.)..gpui_kit::Pixels::MAX)
                        .child(response_view),
                )
                .into_any_element(),
        };

        v_flex()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_send))
            .on_action(cx.listener(Self::on_cancel))
            .on_action(cx.listener(Self::on_new_tab))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_focus_url))
            .on_action(cx.listener(Self::on_format_body))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_toggle_split))
            .size_full()
            .bg(bg)
            .text_color(fg)
            .child(
                // Top workspace tab bar + controls
                h_flex()
                    .w_full()
                    .h(px(38.))
                    .px_2()
                    .gap_2()
                    .items_center()
                    .bg(tab_bar_bg)
                    .border_b_1()
                    .border_color(border_color)
                    .child(
                        div()
                            .px_2()
                            .text_sm()
                            .font_bold()
                            .text_color(cx.theme().primary)
                            .child("Pulse"),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            TabBar::new("workspace-tabs")
                                .small()
                                .max_width(px(220.))
                                .selected_index(self.active_tab_index)
                                .on_click(cx.listener(|this, index, _, cx| {
                                    this.select_tab(*index, cx);
                                }))
                                .suffix(
                                    Button::new("new-request-tab")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Plus)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_tab(window, cx);
                                        })),
                                )
                                .children(tab_items),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                Button::new("toggle-split")
                                    .ghost()
                                    .xsmall()
                                    .icon(match self.split_orientation {
                                        SplitOrientation::Horizontal => IconName::PanelBottom,
                                        SplitOrientation::Vertical => IconName::PanelRight,
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_split(cx);
                                    })),
                            )
                            .child(
                                Button::new("toggle-theme")
                                    .ghost()
                                    .xsmall()
                                    .icon(if is_dark {
                                        IconName::Sun
                                    } else {
                                        IconName::Moon
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_theme(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(split_body))
    }
}
