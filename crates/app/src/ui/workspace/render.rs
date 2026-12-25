use super::*;

impl WorkspaceView {
    fn render_open_requests(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let search = self.open_search.read(cx).value().to_lowercase();
        self.tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| {
                let tab = tab.read(cx);
                format!(
                    "{} {} {}",
                    tab.method.as_str(),
                    tab.tab_title(cx),
                    tab.url_input.read(cx).value()
                )
                .to_lowercase()
                .contains(&search)
            })
            .map(|(index, tab)| {
                let tab = tab.read(cx);
                let id = tab.id;
                let dirty = self.dirty(tab, cx);
                let title = tab.tab_title(cx);
                let selected = index == self.active_tab_index;
                h_flex()
                    .id(SharedString::from(format!("open-{id}")))
                    .w_full()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .rounded_none()
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|style| style.border_1().border_color(cx.theme().ring))
                    .when(selected, |element| {
                        element
                            .bg(cx.theme().sidebar_accent)
                            .text_color(cx.theme().sidebar_accent_foreground)
                            .border_1()
                            .border_color(neo_border_color(cx.theme()))
                    })
                    .when(!selected, |element| {
                        element.hover(|style| style.bg(cx.theme().accent))
                    })
                    .child(
                        div()
                            .w(px(42.))
                            .text_xs()
                            .font_semibold()
                            .text_color(if selected {
                                cx.theme().sidebar_accent_foreground
                            } else {
                                method_color(tab.method, cx.theme())
                            })
                            .child(tab.method.as_str()),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(title))
                    .when(dirty, |element| {
                        element.child(
                            div()
                                .text_color(if selected {
                                    cx.theme().sidebar_accent_foreground
                                } else {
                                    cx.theme().primary
                                })
                                .child("•"),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(index) = this.tab_index(id, cx) {
                            this.select_tab(index, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn collection_rows(
        &self,
        parent: Option<Uuid>,
        depth: usize,
        cx: &mut Context<Self>,
        rows: &mut Vec<AnyElement>,
    ) {
        for folder in self
            .collections
            .folders
            .iter()
            .filter(|folder| folder.parent == parent)
        {
            let id = folder.id;
            let collapsed = self.collapsed_folders.contains(&id);
            let selected = self.selection == Some(Selection::Folder(id));
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("folder-{id}")))
                    .w_full()
                    .gap_1()
                    .py_2()
                    .pr_2()
                    .pl(px(8. + depth as f32 * 12.))
                    .rounded_none()
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|style| style.border_1().border_color(cx.theme().ring))
                    .when(selected, |element| {
                        element
                            .bg(cx.theme().sidebar_accent)
                            .text_color(cx.theme().sidebar_accent_foreground)
                            .border_1()
                            .border_color(neo_border_color(cx.theme()))
                    })
                    .when(!selected, |element| {
                        element.hover(|style| style.bg(cx.theme().accent))
                    })
                    .child(
                        Icon::new(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .with_size(px(13.))
                        .text_color(if selected {
                            cx.theme().sidebar_accent_foreground
                        } else {
                            cx.theme().muted_foreground
                        }),
                    )
                    .child(
                        Icon::new(IconName::Folder)
                            .with_size(px(15.))
                            .text_color(if selected {
                                cx.theme().sidebar_accent_foreground
                            } else {
                                cx.theme().muted_foreground
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .text_sm()
                            .child(folder.name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection = Some(Selection::Folder(id));
                        if !this.collapsed_folders.remove(&id) {
                            this.collapsed_folders.insert(id);
                        }
                        this.persist_session(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            if !collapsed {
                self.collection_rows(Some(id), depth + 1, cx, rows);
                for request in self
                    .collections
                    .requests
                    .iter()
                    .filter(|request| request.folder == id)
                {
                    let request_id = request.id;
                    let selected_request = self.selection == Some(Selection::Request(request_id));
                    rows.push(
                        h_flex()
                            .id(SharedString::from(format!("saved-{request_id}")))
                            .w_full()
                            .gap_1()
                            .pr_2()
                            .pl(px(20. + depth as f32 * 12.))
                            .py_2()
                            .rounded_none()
                            .cursor_pointer()
                            .tab_index(0)
                            .focus_visible(|style| style.border_1().border_color(cx.theme().ring))
                            .when(selected_request, |element| {
                                element
                                    .bg(cx.theme().sidebar_accent)
                                    .text_color(cx.theme().sidebar_accent_foreground)
                                    .border_1()
                                    .border_color(neo_border_color(cx.theme()))
                            })
                            .when(!selected_request, |element| {
                                element.hover(|style| style.bg(cx.theme().accent))
                            })
                            .child(
                                div()
                                    .w(px(42.))
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(if selected_request {
                                        cx.theme().sidebar_accent_foreground
                                    } else {
                                        method_color(request.draft.spec.method, cx.theme())
                                    })
                                    .child(request.draft.spec.method.as_str()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .child(request.draft.spec.display_title()),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.selection = Some(Selection::Request(request_id));
                                this.open_saved(request_id, window, cx);
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
            }
        }
    }

    fn render_collections(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_folder = self.selected_folder();
        let mut rows = vec![];
        self.collection_rows(None, 0, cx, &mut rows);
        let empty = rows.is_empty();
        v_flex()
            .gap_2()
            .size_full()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child("COLLECTIONS"),
                    )
                    .child(
                        Button::new("new-collection")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Plus)
                            .tooltip("New collection")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_form(
                                    FormAction::NewFolder,
                                    String::new(),
                                    None,
                                    window,
                                    cx,
                                )
                            })),
                    ),
            )
            .when(empty, |element| {
                element.child(
                    v_flex()
                        .gap_2()
                        .p_3()
                        .rounded_none()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .size(px(32.))
                                .rounded_none()
                                .border_1()
                                .border_color(neo_border_color(cx.theme()))
                                .bg(cx.theme().primary)
                                .text_color(cx.theme().primary_foreground)
                                .shadow(neo_shadow(cx.theme()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(IconName::Folder).with_size(px(16.))),
                        )
                        .child(div().text_sm().font_semibold().child("Your first collection"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(
                                    "Save a request or create a collection to organize your APIs.",
                                ),
                        )
                        .child(
                            Button::new("first-collection")
                                .small()
                                .outline()
                                .label("New collection")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_form(
                                        FormAction::NewFolder,
                                        String::new(),
                                        None,
                                        window,
                                        cx,
                                    )
                                })),
                        ),
                )
            })
            .child(
                div()
                    .id("collection-tree")
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(self.selection.is_some(), |element| {
                let rename = Button::new("rename-item")
                    .ghost()
                    .xsmall()
                    .label("Rename")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let Some(selection) = this.selection else {
                            return;
                        };
                        let name = match selection {
                            Selection::Folder(id) => this
                                .collections
                                .folders
                                .iter()
                                .find(|folder| folder.id == id)
                                .map(|folder| folder.name.clone()),
                            Selection::Request(id) => this
                                .collections
                                .request(id)
                                .map(|request| request.draft.spec.name.clone()),
                        }
                        .unwrap_or_default();
                        this.start_form(FormAction::Rename(selection), name, None, window, cx);
                    }));
                let add_folder = Button::new("new-folder")
                    .ghost()
                    .xsmall()
                    .label("Folder +")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_form(
                            FormAction::NewFolder,
                            String::new(),
                            selected_folder,
                            window,
                            cx,
                        )
                    }));
                let move_item = Button::new("move-item")
                    .ghost()
                    .xsmall()
                    .label("Move")
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(selection) = this.selection {
                            this.start_form(
                                FormAction::Move(selection),
                                String::new(),
                                None,
                                window,
                                cx,
                            );
                        }
                    }));
                let delete_item = Button::new("delete-item")
                    .ghost()
                    .xsmall()
                    .label("Delete")
                    .on_click(cx.listener(|this, _, window, cx| this.delete_selection(window, cx)));
                element.child(
                    v_flex()
                        .gap_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .pt_2()
                        .child(h_flex().gap_1().child(add_folder).child(rename))
                        .child(h_flex().gap_1().child(move_item).child(delete_item)),
                )
            })
    }

    fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self
            .history
            .iter()
            .map(|entry| {
                let id = entry.id;
                let age = now().saturating_sub(entry.timestamp);
                let time = if age < 60 {
                    "Just now".into()
                } else if age < 3600 {
                    format!("{}m ago", age / 60)
                } else if age < 86400 {
                    format!("{}h ago", age / 3600)
                } else {
                    format!("{}d ago", age / 86400)
                };
                let details = v_flex()
                    .id(SharedString::from(format!("history-open-{id}")))
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|style| style.border_1().border_color(cx.theme().ring))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().primary)
                                    .child(entry.method.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(entry.status.clone()),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(time),
                            ),
                    )
                    .child(div().text_sm().truncate().child(entry.url.clone()))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_history(id, window, cx)),
                    );
                let delete = Button::new(SharedString::from(format!("history-delete-{id}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Delete)
                    .tooltip("Delete history entry")
                    .on_click(cx.listener(move |this, _, _, cx| this.delete_history(id, cx)));
                h_flex()
                    .w_full()
                    .gap_1()
                    .px_2()
                    .py_2()
                    .rounded_none()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(details)
                    .child(delete)
            })
            .collect::<Vec<_>>();
        v_flex()
            .size_full()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child("REQUEST HISTORY"),
            )
            .child(Input::new(&self.history_search).small().cleanable(true))
            .when(rows.is_empty(), |element| {
                element.child(
                    div()
                        .p_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("No matching requests"),
                )
            })
            .child(
                div()
                    .id("history-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(self.history_page > 0 || self.history_has_more, |element| {
                element.child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Button::new("previous-history-page")
                                .ghost()
                                .xsmall()
                                .label("Previous")
                                .disabled(self.history_page == 0)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.history_page = this.history_page.saturating_sub(1);
                                    this.refresh_history(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Page {}", self.history_page + 1)),
                        )
                        .child(
                            Button::new("next-history-page")
                                .ghost()
                                .xsmall()
                                .label("Next")
                                .disabled(!self.history_has_more)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.history_page += 1;
                                    this.refresh_history(cx);
                                    cx.notify();
                                })),
                        ),
                )
            })
    }

    fn render_open_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child("OPEN REQUESTS"),
                    )
                    .child(
                        Button::new("sidebar-new-request")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Plus)
                            .tooltip("New request")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_tab(window, cx);
                            })),
                    ),
            )
            .child(Input::new(&self.open_search).small().cleanable(true))
            .child(
                div()
                    .id("open-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.render_open_requests(cx)),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let navigation = self.navigation;
        let section = match navigation {
            Navigation::Collections => self.render_collections(cx).into_any_element(),
            Navigation::History => self.render_history(cx).into_any_element(),
            Navigation::Open => self.render_open_section(cx).into_any_element(),
        };
        v_flex()
            .w(px(236.))
            .flex_shrink_0()
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .p_3()
            .gap_3()
            .child(
                h_flex().w_full().gap_1().children(
                    [
                        (Navigation::Collections, "Collections", "collections-nav"),
                        (Navigation::History, "History", "history-nav"),
                        (Navigation::Open, "Open", "open-nav"),
                    ]
                    .into_iter()
                    .map(|(target, label, id)| {
                        Button::new(id)
                            .small()
                            .label(label)
                            .when(navigation == target, |button| button.primary())
                            .when(navigation != target, |button| button.ghost())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.navigation = target;
                                this.persist_session(cx);
                                if target == Navigation::History {
                                    this.refresh_history(cx);
                                }
                                cx.notify();
                            }))
                    }),
                ),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(section))
            .child(
                h_flex()
                    .w_full()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .pt_2()
                    .items_center()
                    .justify_between()
                    .child(
                        Button::new("sidebar-settings")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .label("Settings")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_theme(window, cx);
                                this.settings_open = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Local workspace"),
                    ),
            )
    }

    fn render_theme_choices(&self, manage: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self
            .theme_preview
            .as_deref()
            .unwrap_or(&self.preferences.theme);
        let mut choices = vec![
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    Button::new("system-appearance")
                        .small()
                        .label("System appearance")
                        .when(selected == SYSTEM_THEME, |b| b.primary())
                        .when(selected != SYSTEM_THEME, |b| b.outline())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.preview_theme(SYSTEM_THEME.into(), window, cx)
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Follow your operating system"),
                )
                .into_any_element(),
        ];
        for entry in &self.themes.entries {
            let id = entry.id.clone();
            let remove_id = id.clone();
            let title = entry.config.name.clone();
            let mode = if entry.config.mode.is_dark() {
                "Dark"
            } else {
                "Light"
            };
            let palette = [
                &entry.config.colors.background,
                &entry.config.colors.foreground,
                &entry.config.colors.primary,
            ]
            .into_iter()
            .filter_map(|color| color.as_ref())
            .filter_map(|color| gpui_kit::component::try_parse_color(color).ok())
            .collect::<Vec<_>>();
            choices.push(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new(SharedString::from(format!("theme-{id}")))
                            .small()
                            .label(title)
                            .when(selected == id, |button| button.primary())
                            .when(selected != id, |button| button.outline())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.preview_theme(id.clone(), window, cx)
                            })),
                    )
                    .child(h_flex().gap_1().children(palette.into_iter().map(|color| {
                        div()
                            .size(px(17.))
                            .rounded_none()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(color)
                    })))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(mode),
                    )
                    .when(entry.source.is_some() && manage, |element| {
                        element.child(
                            Button::new(SharedString::from(format!("remove-{remove_id}")))
                                .ghost()
                                .xsmall()
                                .label("Remove pack")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.remove_theme(&remove_id, window, cx)
                                })),
                        )
                    })
                    .into_any_element(),
            );
        }
        v_flex().gap_2().children(choices).child(
            h_flex()
                .pt_2()
                .gap_2()
                .child(
                    Button::new("apply-theme")
                        .primary()
                        .small()
                        .label("Apply theme")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.confirm_theme(window, cx)),
                        ),
                )
                .child(
                    Button::new("cancel-preview")
                        .ghost()
                        .small()
                        .label("Cancel preview")
                        .on_click(cx.listener(|this, _, window, cx| this.cancel_theme(window, cx))),
                )
                .when(manage, |element| {
                    element.child(
                        Button::new("import-theme")
                            .outline()
                            .small()
                            .label("Import JSON…")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.import_theme(window, cx)),
                            ),
                    )
                }),
        )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self
            .store
            .as_ref()
            .map(|store| {
                store
                    .collection_path(&self.preferences)
                    .display()
                    .to_string()
            })
            .unwrap_or_else(|| "Unavailable".into());
        let storage_path = self
            .store
            .as_ref()
            .map(|store| store.directory().display().to_string())
            .unwrap_or_else(|| "Unavailable".into());
        div().id("settings-view").size_full().overflow_y_scroll().child(v_flex().w_full().max_w(px(750.)).mx_auto().p_6().gap_5()
            .child(h_flex().items_center().justify_between().child(div().text_lg().font_semibold().child("Settings")).child(Button::new("exit-settings").ghost().small().label("Back to workspace").on_click(cx.listener(|this, _, window, cx| { this.cancel_theme(window, cx); this.settings_open = false; cx.notify(); }))))
            .child(v_flex().gap_3().p_4().rounded_none().bg(cx.theme().secondary).border_1().border_color(cx.theme().border)
                .child(div().font_semibold().child("Appearance"))
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Preview a theme, then apply it to remember your choice."))
                .child(self.render_theme_choices(true, cx)))
            .child(v_flex().gap_3().p_4().rounded_none().bg(cx.theme().secondary).border_1().border_color(cx.theme().border)
                .child(div().font_semibold().child("History retention"))
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("History contains full requests and responses on this device, including any credentials you send."))
                .child(h_flex().gap_2().items_center().child(div().w(px(100.)).child(Input::new(&self.retention_input).small()))
                    .child(Button::new("set-retention").outline().small().label("Set days").on_click(cx.listener(|this, _, _, cx| {
                        match this.retention_input.read(cx).value().trim().parse::<u32>() { Ok(days) if days > 0 => this.set_retention(Some(days), cx), _ => { this.notice = Some("Enter a positive number of days.".into()); cx.notify(); } }
                    })))
                    .child(Button::new("retain-forever").small().label("Keep indefinitely").when(self.preferences.retention_days.is_none(), |b| b.primary()).when(self.preferences.retention_days.is_some(), |b| b.outline()).on_click(cx.listener(|this, _, _, cx| this.set_retention(None, cx)))))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(match self.preferences.retention_days { Some(days) => format!("Current retention: {days} days"), None => "Current retention: indefinite".into() })))
            .child(v_flex().gap_3().p_4().rounded_none().bg(cx.theme().secondary).border_1().border_color(cx.theme().border)
                .child(div().font_semibold().child("Local storage"))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Collections file"))
                .child(div().text_sm().child(path))
                .child(Button::new("choose-collections-path").outline().small().label("Choose directory…").on_click(cx.listener(|this, _, window, cx| this.choose_collection_directory(window, cx))))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child("History, session and preferences"))
                .child(div().text_sm().child(storage_path))))
    }

    fn render_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = &self.form else {
            return div().into_any_element();
        };
        let title = match form.action {
            FormAction::NewFolder => "New collection or folder",
            FormAction::Rename(_) => "Rename item",
            FormAction::Move(_) => "Move item",
            FormAction::SaveAs(_) => "Save request",
        };
        let choose_destination = matches!(
            form.action,
            FormAction::NewFolder | FormAction::Move(_) | FormAction::SaveAs(_)
        );
        let excluded_folders = match form.action {
            FormAction::Move(Selection::Folder(id)) => self.collections.descendants(id),
            _ => vec![],
        };
        let folder_label = if matches!(form.action, FormAction::SaveAs(_)) {
            "Create default collection"
        } else {
            "Top level"
        };
        let show_root = !matches!(form.action, FormAction::Move(Selection::Request(_)));
        let destination = form.destination;
        v_flex()
            .p_3()
            .gap_2()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().font_semibold().child(title))
            .when(!matches!(form.action, FormAction::Move(_)), |element| {
                element.child(Input::new(&form.input).small())
            })
            .when(choose_destination, |element| {
                element.child(
                    div()
                        .id("destination-list")
                        .w_full()
                        .max_h(px(118.))
                        .overflow_y_scroll()
                        .child(
                            v_flex()
                                .gap_1()
                                .when(show_root, |element| {
                                    element.child(
                                        Button::new("destination-root")
                                            .small()
                                            .label(folder_label)
                                            .when(destination.is_none(), |b| b.primary())
                                            .when(destination.is_some(), |b| b.ghost())
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(form) = &mut this.form {
                                                    form.destination = None;
                                                }
                                                cx.notify();
                                            })),
                                    )
                                })
                                .children(
                                    self.collections
                                        .folders
                                        .iter()
                                        .filter(|folder| !excluded_folders.contains(&folder.id))
                                        .map(|folder| {
                                            let id = folder.id;
                                            Button::new(SharedString::from(format!(
                                                "destination-{id}"
                                            )))
                                            .small()
                                            .label(folder.name.clone())
                                            .when(destination == Some(id), |b| b.primary())
                                            .when(destination != Some(id), |b| b.ghost())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(form) = &mut this.form {
                                                    form.destination = Some(id);
                                                }
                                                cx.notify();
                                            }))
                                        }),
                                ),
                        ),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("submit-form")
                            .primary()
                            .small()
                            .label("Confirm")
                            .on_click(cx.listener(|this, _, _, cx| this.submit_form(cx))),
                    )
                    .child(
                        Button::new("cancel-form")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.form = None;
                                this.pending_close = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.active_tab();
        let active_id = active.read(cx).id;
        let notice = self.notice.clone().or_else(|| {
            active
                .read(cx)
                .history_notice
                .as_ref()
                .map(|notice| notice.to_string())
        });
        let active_title = active.read(cx).tab_title(cx);
        let dirty = self.dirty(active.read(cx), cx);
        let saved = active.read(cx).source.is_some();
        let border = cx.theme().border;
        let background = cx.theme().background;
        let sidebar_visible = self.sidebar_open;
        let compact_header = window.viewport_size().width < px(700.);
        let stacked = self.split_orientation == SplitOrientation::Vertical
            || window.viewport_size().width < if sidebar_visible { px(910.) } else { px(640.) };
        let tab_items: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, entity)| {
                let tab = entity.read(cx);
                let id = tab.id;
                let mut item = Tab::new()
                    .prefix(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(method_color(tab.method, cx.theme()))
                            .child(tab.method.as_str()),
                    )
                    .label(if self.dirty(tab, cx) {
                        SharedString::from(format!("{} •", tab.tab_title(cx)))
                    } else {
                        tab.tab_title(cx)
                    });
                if self.tabs.len() > 1 {
                    item = item.suffix(
                        Button::new(("close-tab", index))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Close request")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.request_close(id, window, cx);
                            })),
                    );
                }
                item
            })
            .collect();
        let request = render_request_pane(active.clone(), cx);
        let response = render_response_pane(active, cx);
        let sizes = if stacked {
            &self.vertical_sizes
        } else {
            &self.horizontal_sizes
        };
        let mut request_panel = resizable_panel()
            .when(stacked, |panel| panel.w_full())
            .when(!stacked, |panel| panel.h_full())
            .size_range(px(if stacked { 180. } else { 300. })..gpui_kit::Pixels::MAX)
            .child(request);
        let mut response_panel = resizable_panel()
            .when(stacked, |panel| panel.w_full())
            .when(!stacked, |panel| panel.h_full())
            .size_range(px(if stacked { 180. } else { 300. })..gpui_kit::Pixels::MAX)
            .child(response);
        if sizes.len() == 2 {
            request_panel = request_panel.size(px(sizes[0]));
            response_panel = response_panel.size(px(sizes[1]));
        }
        let weak = cx.weak_entity();
        let body = if stacked {
            v_resizable("pulse-split-v")
        } else {
            h_resizable("pulse-split-h")
        }
        .child(request_panel)
        .child(response_panel)
        .on_resize(move |state, _, cx| {
            let sizes = state
                .read(cx)
                .sizes()
                .iter()
                .map(|size| f32::from(*size))
                .collect();
            let _ = weak.update(cx, |this, cx| {
                if stacked {
                    this.vertical_sizes = sizes;
                } else {
                    this.horizontal_sizes = sizes;
                }
                this.persist_session(cx);
            });
        });
        let title = if dirty {
            format!("{active_title} •")
        } else {
            active_title.to_string()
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
            .on_action(cx.listener(Self::on_save))
            .on_action(cx.listener(Self::on_save_as))
            .size_full()
            .bg(background)
            .text_color(cx.theme().foreground)
            .child(
                h_flex()
                    .w_full()
                    .h(px(54.))
                    .px_3()
                    .gap_3()
                    .items_center()
                    .bg(cx.theme().sidebar)
                    .border_b_1()
                    .border_color(border)
                    .child(
                        Button::new("toggle-sidebar")
                            .ghost()
                            .small()
                            .icon(IconName::PanelLeft)
                            .tooltip("Toggle sidebar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sidebar_open = !this.sidebar_open;
                                this.persist_session(cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .size(px(28.))
                                    .rounded_none()
                                    .border_1()
                                    .border_color(neo_border_color(cx.theme()))
                                    .bg(cx.theme().primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .shadow(neo_shadow(cx.theme()))
                                    .font_bold()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child("P"),
                            )
                            .child(div().font_semibold().text_lg().child("Pulse")),
                    )
                    .when(!compact_header, |element| {
                        element.child(div().w(px(1.)).h(px(21.)).bg(border))
                    })
                    .when(!compact_header, |element| {
                        element.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("Workspace"),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .rounded_none()
                            .border_1()
                            .border_color(neo_border_color(cx.theme()))
                            .shadow(neo_shadow(cx.theme()))
                            .child(
                                Button::new("global-new-request")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .when(!compact_header, |button| button.label("New request"))
                                    .tooltip("New request")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_tab(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        Button::new("toggle-theme")
                            .ghost()
                            .small()
                            .icon(if cx.theme().is_dark() {
                                IconName::Moon
                            } else {
                                IconName::Sun
                            })
                            .label("Theme")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_theme(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("global-settings")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .tooltip("Settings")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_theme(window, cx);
                                this.settings_open = !this.settings_open;
                                cx.notify();
                            })),
                    ),
            )
            .when(self.theme_picker, |element| {
                element.child(
                    div()
                        .id("quick-theme-picker")
                        .max_h(px(320.))
                        .overflow_y_scroll()
                        .bg(cx.theme().secondary)
                        .border_b_1()
                        .border_color(border)
                        .p_3()
                        .child(self.render_theme_choices(false, cx)),
                )
            })
            .when(notice.is_some(), |element| {
                element.child(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_2()
                        .items_center()
                        .bg(cx.theme().accent)
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .child(notice.clone().unwrap_or_default()),
                        )
                        .child(
                            Button::new("dismiss-notice")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.notice = None;
                                    this.active_tab().update(cx, |tab, cx| {
                                        tab.history_notice = None;
                                        cx.notify();
                                    });
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .overflow_hidden()
                    .when(sidebar_visible, |element| {
                        element.child(self.render_sidebar(cx))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(if self.settings_open {
                                self.render_settings(cx).into_any_element()
                            } else {
                                v_flex()
                                    .size_full()
                                    .overflow_hidden()
                                    .child(
                                        h_flex()
                                            .h(px(34.))
                                            .w_full()
                                            .px_2()
                                            .bg(cx.theme().tab_bar)
                                            .border_b_1()
                                            .border_color(border)
                                            .child(
                                                TabBar::new("workspace-tabs")
                                                    .small()
                                                    .size_full()
                                                    .max_width(px(210.))
                                                    .selected_index(self.active_tab_index)
                                                    .on_click(cx.listener(|this, index, _, cx| {
                                                        this.select_tab(*index, cx)
                                                    }))
                                                    .children(tab_items),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .px_4()
                                            .py_3()
                                            .gap_2()
                                            .items_center()
                                            .border_b_1()
                                            .border_color(border)
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .text_lg()
                                                            .font_semibold()
                                                            .truncate()
                                                            .child(title),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(if dirty {
                                                                "Unsaved changes"
                                                            } else if saved {
                                                                "Saved"
                                                            } else {
                                                                "New request"
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                Button::new("save-request")
                                                    .outline()
                                                    .small()
                                                    .label("Save")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.save_tab(
                                                                active_id, false, window, cx,
                                                            )
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new("save-request-as")
                                                    .ghost()
                                                    .small()
                                                    .label("Save as…")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.save_tab(
                                                                active_id, true, window, cx,
                                                            )
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new("toggle-split")
                                                    .ghost()
                                                    .small()
                                                    .icon(if stacked {
                                                        IconName::PanelRight
                                                    } else {
                                                        IconName::PanelBottom
                                                    })
                                                    .tooltip("Change split orientation")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.toggle_split(cx)
                                                    })),
                                            ),
                                    )
                                    .when(self.form.is_some(), |element| {
                                        element.child(self.render_form(cx))
                                    })
                                    .child(div().flex_1().min_h_0().overflow_hidden().child(body))
                                    .into_any_element()
                            }),
                    ),
            )
    }
}
