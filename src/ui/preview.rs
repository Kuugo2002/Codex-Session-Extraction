use super::*;
use chrono::{DateTime, Local};
use gpui_kit::component::text::{
    MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView, markdown_ast::Node,
};

struct ImagePlaceholder;

impl MarkdownPlugin for ImagePlaceholder {
    fn name(&self) -> &str {
        "image-placeholder"
    }

    fn parse(&self, node: &Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let alt = match node {
            Node::Image(image) => &image.alt,
            Node::ImageReference(image) => &image.alt,
            _ => return None,
        };
        let label = if alt.is_empty() {
            "[图片]".into()
        } else {
            format!("[图片：{alt}]")
        };
        Some(MarkdownNode::new(self.name().to_owned(), ()).text(label))
    }
}

pub(super) fn extensions() -> MarkdownExtensions {
    MarkdownExtensions::default()
        .raw_html(false)
        .plugin(ImagePlaceholder)
}

fn web_link(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
    })
}

fn local_time(input: &str) -> String {
    DateTime::parse_from_rfc3339(input)
        .map(|date| {
            date.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| input.to_owned())
}

impl Extractor {
    pub(super) fn refresh_messages(&mut self, cx: &mut Context<Self>) {
        self.visible_messages.clear();
        if let Some(Ok(transcript)) = &self.transcript {
            self.visible_messages.extend(
                transcript
                    .messages
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| !m.progress || self.options.progress)
                    .map(|(i, _)| i),
            );
        }
        self.messages.reset(self.visible_messages.len());
        cx.notify();
    }

    fn message(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(Ok(transcript)) = &self.transcript else {
            return div().into_any_element();
        };
        let i = self.visible_messages[index];
        let message = &transcript.messages[i];
        let user = message.role == "user";
        let role = if user {
            "用户"
        } else if message.progress {
            "Codex · 过程"
        } else {
            "Codex"
        };
        let avatar = if user {
            cx.theme().muted
        } else {
            cx.theme().primary
        };
        let text = TextView::markdown(("body", i), message.text.clone())
            .markdown_extensions(self.markdown.clone())
            .selectable(true)
            .scrollable(false)
            .link(|link, _| web_link(&link.url).then(|| link.clone()))
            .image_source(|_| "icons/image.svg".into());
        v_flex()
            .w_full()
            .px_6()
            .py_4()
            .gap_2()
            .when(index > 0, |el| {
                el.border_t_1().border_color(cx.theme().border)
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .size_6()
                            .rounded_md()
                            .justify_center()
                            .bg(avatar)
                            .when(!user, |el| el.text_color(cx.theme().primary_foreground))
                            .child(
                                Icon::new(if user { Glyph::User } else { Glyph::Terminal }).small(),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(role),
                    )
                    .when(self.options.timestamps && !message.time.is_empty(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(local_time(&message.time)),
                        )
                    }),
            )
            .child(
                div()
                    .ml_8()
                    .min_w_0()
                    .text_sm()
                    .line_height(relative(1.6))
                    .child(text),
            )
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &self.browser;
        let busy = self.busy.is_some();
        let selected = b.checked.len();
        let selection = if selected == 0 {
            if self.current.is_some() {
                "导出当前记录"
            } else {
                "未选择会话"
            }
            .to_owned()
        } else {
            let hidden = selected - b.count_checked(&b.filtered);
            let mut text = format!("已选 {selected} 条记录");
            if hidden > 0 {
                text.push_str(&format!("（含 {hidden} 条隐藏项）"));
            }
            text
        };
        let can_save = selected > 0 || matches!(self.transcript, Some(Ok(_)));
        v_flex()
            .flex_none()
            .px_5()
            .py_4()
            .gap_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_4()
                    .child(
                        Checkbox::new("timestamps")
                            .small()
                            .label("时间戳")
                            .checked(self.options.timestamps)
                            .disabled(busy)
                            .on_change(cx.listener(|this, value, _, cx| {
                                this.options.timestamps = *value;
                                this.messages.remeasure();
                                cx.notify();
                            })),
                    )
                    .child(
                        Checkbox::new("progress")
                            .small()
                            .label("过程消息")
                            .checked(self.options.progress)
                            .disabled(busy)
                            .on_change(cx.listener(|this, value, _, cx| {
                                this.options.progress = *value;
                                this.refresh_messages(cx);
                            })),
                    )
                    .child(
                        Checkbox::new("metadata")
                            .small()
                            .label("会话 ID 和路径")
                            .checked(self.options.metadata)
                            .disabled(busy)
                            .on_change(cx.listener(|this, value, _, cx| {
                                this.options.metadata = *value;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(selection),
                    )
                    .when(selected > 0, |el| {
                        el.child(
                            Button::new("clear")
                                .small()
                                .ghost()
                                .label("清空勾选")
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.browser.checked.clear();
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("export")
                            .primary()
                            .icon(Glyph::Download)
                            .label("导出 Markdown")
                            .disabled(busy || !can_save)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.folder(true, window, cx);
                            })),
                    ),
            )
    }

    pub(super) fn preview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut header = v_flex()
            .flex_none()
            .px_6()
            .py_4()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border);
        if let Some(i) = self.current {
            let row = &self.browser.rows[i];
            let meta = [
                row.project.as_ref().map_or("", |p| p.name.as_str()),
                &row.cwd,
                &row.id,
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
            header = header
                .child(
                    div()
                        .truncate()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(row.title.clone()),
                )
                .child(
                    div()
                        .id("metadata-line")
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(meta.clone())
                        .tooltip(move |window, cx| Tooltip::new(meta.clone()).build(window, cx)),
                );
        } else {
            header = header.child("会话预览");
        }
        let hint = match &self.transcript {
            None if self.current.is_none() && self.busy.is_none() => {
                Some("请选择会话目录或调整搜索条件")
            }
            None => Some("正在读取…"),
            Some(Err(error)) => Some(error.as_str()),
            Some(Ok(t)) => {
                if t.skipped > 0 {
                    header = header.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().warning)
                            .child(format!("已跳过 {} 行无效记录", t.skipped)),
                    );
                }
                self.visible_messages
                    .is_empty()
                    .then_some("当前选项下没有可显示的消息")
            }
        };
        let body = div().flex_1().min_h_0();
        let body = if let Some(hint) = hint {
            body.child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .gap_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(Glyph::MessagesSquare).size_8())
                    .child(hint.to_owned()),
            )
        } else {
            body.child(
                list(
                    self.messages.clone(),
                    cx.processor(|view, i, _, cx| view.message(i, cx)),
                )
                .size_full(),
            )
            .vertical_scrollbar(&self.messages)
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(body)
            .child(self.footer(cx))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_http_links_open() {
        for url in ["https://example.com", "HTTP://example.org/path"] {
            assert!(super::web_link(url));
        }
        for url in [
            "file:///tmp/log",
            "javascript:void(0)",
            "data:,text",
            "x://example.com",
            "../local",
        ] {
            assert!(!super::web_link(url));
        }
    }
}
