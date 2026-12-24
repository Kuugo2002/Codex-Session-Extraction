use super::*;
use crate::browser::{Entry, Filter, Grouping};
use chrono::{DateTime, Local};
use gpui_kit::component::Selectable;

fn date(seconds: u64, full: bool) -> String {
    DateTime::from_timestamp(seconds as i64, 0)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format(if full {
                    "%Y-%m-%d %H:%M:%S"
                } else {
                    "%Y-%m-%d"
                })
                .to_string()
        })
        .unwrap_or_default()
}

impl Extractor {
    fn group_checkbox(&self, group: Option<usize>, cx: &mut Context<Self>) -> Checkbox {
        let b = &self.browser;
        let indices = group.map_or(&b.filtered, |i| &b.groups[i].indices);
        let count = b.count_checked(indices);
        let checkbox = Checkbox::new(("check-group", group.map_or(0, |i| i + 1)))
            .small()
            .checked(count > 0 && count == indices.len())
            .indeterminate(count > 0 && count < indices.len())
            .disabled(indices.is_empty() || self.busy.is_some())
            .on_change(cx.listener(move |this, value, _, cx| {
                this.browser.check(group, *value);
                cx.notify();
            }));
        match group {
            None => checkbox.label("全选结果"),
            Some(i) => checkbox.accessibility_label(format!("选择整组 {}", b.groups[i].title)),
        }
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &self.browser;
        let busy = self.busy.is_some();
        let groups = b.groups.len();
        let n = b.filtered.len();
        let count = match b.grouping {
            Grouping::Project => format!("{groups} 个项目 · {n} 个对话"),
            Grouping::Session => format!("{groups} 个会话 · {n} 条记录"),
            Grouping::Flat => format!("{n} 条记录"),
        };
        let filters = [
            (Filter::Active, "未归档"),
            (Filter::Archived, "已归档"),
            (Filter::All, "全部"),
        ];
        let modes = [
            (Grouping::Project, "按项目分类"),
            (Grouping::Session, "按会话 ID 分组"),
            (Grouping::Flat, "不分类"),
        ];
        let grouping = b.grouping;
        let view = cx.weak_entity();
        let controls = v_flex()
            .flex_none()
            .gap_3()
            .p_4()
            .child(
                Input::new(&self.query)
                    .prefix(Icon::new(Glyph::Search).small())
                    .cleanable(true)
                    .disabled(busy),
            )
            .child(
                h_flex()
                    .p_1()
                    .rounded_lg()
                    .bg(cx.theme().muted)
                    .gap_1()
                    .children(filters.into_iter().map(|(filter, label)| {
                        Button::new(label)
                            .flex_1()
                            .small()
                            .ghost()
                            .label(label)
                            .selected(b.filter == filter)
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.browser.filter = filter;
                                this.filter(cx);
                            }))
                    })),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Button::new("group")
                            .outline()
                            .small()
                            .icon(Glyph::ChevronDown)
                            .label(modes.iter().find(|(mode, _)| *mode == grouping).unwrap().1)
                            .disabled(busy)
                            .dropdown_menu(move |mut menu, _, _| {
                                for (mode, label) in modes {
                                    let view = view.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new(label)
                                            .checked(mode == grouping)
                                            .on_click(move |_, _, cx| {
                                                let _ = view.update(cx, |this, cx| {
                                                    this.browser.grouping = mode;
                                                    this.filter(cx);
                                                });
                                            }),
                                    );
                                }
                                menu
                            }),
                    )
                    .when(b.groups.iter().any(|g| g.grouped), |row| {
                        row.child(
                            Button::new("fold")
                                .small()
                                .ghost()
                                .disabled(busy)
                                .label(if b.all_open() {
                                    "全部收起"
                                } else {
                                    "全部展开"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.browser.toggle_all();
                                    this.sessions.reset_with_uniform_height(
                                        this.browser.entries.len(),
                                        px(54.),
                                    );
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(self.group_checkbox(None, cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(count),
                    ),
            );

        v_flex()
            .flex_none()
            .h_full()
            .w(relative(0.31))
            .min_w(px(300.))
            .max_w(px(420.))
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.25))
            .child(controls)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .when_else(
                        b.entries.is_empty(),
                        |el| {
                            el.child(
                                div()
                                    .p_6()
                                    .text_sm()
                                    .text_center()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if busy {
                                        "正在读取…"
                                    } else {
                                        "没有匹配的会话"
                                    }),
                            )
                        },
                        |el| {
                            el.child(
                                list(
                                    self.sessions.clone(),
                                    cx.processor(|view, i, _, cx| {
                                        let entry = match view.browser.entries[i] {
                                            Entry::Header(g) => {
                                                view.group_header(g, i, cx).into_any_element()
                                            }
                                            Entry::Record { index, grouped } => {
                                                view.record(index, grouped, cx).into_any_element()
                                            }
                                        };
                                        div().w_full().px_2().child(entry).into_any_element()
                                    }),
                                )
                                .size_full(),
                            )
                            .vertical_scrollbar(&self.sessions)
                        },
                    ),
            )
    }

    fn group_header(&self, i: usize, position: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &self.browser;
        let group = &b.groups[i];
        let first = &b.rows[group.indices[0]];
        let path = if b.grouping == Grouping::Project {
            &first.cwd
        } else {
            &first.session_id
        };
        let tip = format!("{}\n{path}", group.title);
        let expanded = b.expanded(i);
        let size = group.indices.len();
        h_flex()
            .h(px(40.))
            .w_full()
            .px_2()
            .gap_2()
            .text_sm()
            .child(self.group_checkbox(Some(i), cx))
            .child(
                h_flex()
                    .id(("group", i))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_1()
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .child(
                        Icon::new(if expanded {
                            Glyph::ChevronDown
                        } else {
                            Glyph::ChevronRight
                        })
                        .small(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(group.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(size.to_string()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.busy.is_some() {
                            return;
                        }
                        this.browser.toggle(i);
                        let start = position + 1;
                        if expanded {
                            this.sessions.splice(start..start + size, 0);
                        } else {
                            this.sessions.splice(start..start, size);
                        }
                        cx.notify();
                    })),
            )
    }

    fn record(&self, i: usize, grouped: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &self.browser;
        let row = &b.rows[i];
        let active = self.current == Some(i);
        let busy = self.busy.is_some();
        let mut meta = date(row.updated, false);
        if row.archived {
            meta.push_str("  ·  已归档");
        }
        let subtitle = match b.grouping {
            Grouping::Project => "",
            Grouping::Session if grouped && row.id != row.session_id => "子会话",
            Grouping::Session if grouped => "主会话",
            _ => row.project_name(),
        };
        if !subtitle.is_empty() {
            meta.push_str("  ·  ");
            meta.push_str(subtitle);
        }
        let tip = row.title.clone();
        let accent = cx.theme().primary;
        h_flex()
            .id(("entry", i))
            .w_full()
            .px_2()
            .gap_2()
            .h(px(58.))
            .rounded_md()
            .when_else(
                active,
                |el| el.bg(cx.theme().accent),
                |el| el.hover(|el| el.bg(cx.theme().muted)),
            )
            .child(
                Checkbox::new(("checked", i))
                    .small()
                    .accessibility_label(format!("选择 {}", row.title))
                    .checked(b.checked.contains(&i))
                    .disabled(busy)
                    .on_change(cx.listener(move |this, value, _, cx| {
                        if *value {
                            this.browser.checked.insert(i);
                        } else {
                            this.browser.checked.remove(&i);
                        }
                        cx.notify();
                    })),
            )
            .child(
                v_flex()
                    .id(("record", i))
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .justify_center()
                    .gap_1()
                    .when(b.grouping == Grouping::Project, |el| el.pl_1())
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .when(active, |el| {
                                el.text_color(accent).font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(row.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(meta),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.busy.is_none() {
                            this.select(Some(i), cx);
                        }
                    })),
            )
            .when_some(b.versions.get(&i), |el, versions| {
                let view = cx.weak_entity();
                let total = versions.len();
                let n = versions.iter().position(|&v| v == i).unwrap() + 1;
                el.child(
                    Button::new(("version", i))
                        .xsmall()
                        .outline()
                        .label(format!("{n}/{total}"))
                        .icon(Glyph::ChevronDown)
                        .tooltip("切换记录，按修改时间从新到旧排列")
                        .disabled(busy)
                        .dropdown_menu(move |mut menu, _, cx| {
                            menu = menu.scrollable(true).max_h(px(300.));
                            let Some(view) = view.upgrade() else {
                                return menu;
                            };
                            let b = &view.read(cx).browser;
                            let Some(versions) = b.versions.get(&i) else {
                                return menu;
                            };
                            for (n, &next) in versions.iter().enumerate() {
                                let row = &b.rows[next];
                                let label = format!(
                                    "{}/{} · {}{}",
                                    n + 1,
                                    total,
                                    date(row.updated, true),
                                    if row.archived { " · 归档" } else { "" }
                                );
                                let view = view.downgrade();
                                menu = menu.item(
                                    PopupMenuItem::new(label).checked(next == i).on_click(
                                        move |_, _, cx| {
                                            let _ = view.update(cx, |this, cx| {
                                                this.browser.choose_version(i, next);
                                                this.select(Some(next), cx);
                                            });
                                        },
                                    ),
                                );
                            }
                            menu
                        }),
                )
            })
    }
}
