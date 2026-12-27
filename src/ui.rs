mod dialogs;
mod preview;
mod sidebar;
mod theme;

use crate::{
    browser::Browser,
    library::Source,
    session::{Options, Transcript},
};
use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        ActiveTheme, Disableable, Icon, Sizable, Theme, ThemeMode, TitleBar, WindowExt,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu, PopupMenuItem},
        scroll::ScrollableElement,
        text::MarkdownExtensions,
        tooltip::Tooltip,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

pub struct Extractor {
    source: Option<Source>,
    browser: Browser,
    current: Option<usize>,
    query: Entity<InputState>,
    host: Entity<InputState>,
    directory: Entity<InputState>,
    sessions: ListState,
    messages: ListState,
    visible_messages: Vec<usize>,
    transcript: Option<Result<Transcript, String>>,
    markdown: MarkdownExtensions,
    options: Options,
    busy: Option<String>,
    revision: u64,
    _search: Subscription,
    appearance: Option<Subscription>,
}

impl Extractor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::apply(window.appearance().into(), window, cx);
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::apply(window.appearance().into(), window, cx);
        });
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("搜索标题、项目或会话 ID"));
        let host = cx.new(|cx| InputState::new(window, cx).placeholder("主机别名或 user@host"));
        let directory =
            cx.new(|cx| InputState::new(window, cx).placeholder("默认使用 CODEX_HOME 或 ~/.codex"));
        let search = cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(cx);
            }
        });
        let mut view = Self {
            query,
            host,
            directory,
            source: None,
            browser: Browser::default(),
            current: None,
            sessions: ListState::new(0, ListAlignment::Top, px(240.)),
            messages: ListState::new(0, ListAlignment::Top, px(400.)),
            visible_messages: vec![],
            transcript: None,
            markdown: preview::extensions(),
            options: Options {
                progress: false,
                timestamps: true,
                metadata: false,
            },
            busy: None,
            revision: 0,
            _search: search,
            appearance: Some(appearance),
        };
        view.local(window, cx);
        view
    }

    fn local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Source::local() {
            Ok(source) => self.scan(source, window, cx),
            Err(error) => dialogs::report("无法读取会话目录", error, window, cx),
        }
    }

    fn scan(&mut self, mut source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = Some(format!("正在扫描 {}…", source.label()));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (source, result) = cx
                .background_spawn(async move {
                    let result = source.scan();
                    (source, result)
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = None;
                match result {
                    Ok((rows, failed)) => {
                        view.source = Some(source);
                        view.browser = Browser::new(rows, view.browser.grouping);
                        view.query
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        view.current = None;
                        view.filter(cx);
                        if failed > 0 {
                            dialogs::report(
                                "扫描完成",
                                format!("{failed} 个文件或目录无法读取或识别。"),
                                window,
                                cx,
                            );
                        }
                    }
                    Err(error) => {
                        let (title, hint) = match source {
                            Source::Local(_) => (
                                "无法读取会话目录",
                                "请使用「选择目录」指定 .codex 或 sessions 文件夹。",
                            ),
                            Source::Ssh(_) => (
                                "无法读取远程会话",
                                "请检查 SSH 免交互登录、远程 Python 3 和 Codex 目录。",
                            ),
                        };
                        dialogs::report(title, format!("{error}\n{hint}"), window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let current = self
            .browser
            .rebuild(&self.query.read(cx).value(), self.current);
        self.sessions
            .reset_with_uniform_height(self.browser.entries.len(), px(54.));
        if self.current != current || current.is_none() {
            self.select(current, cx);
        } else {
            cx.notify();
        }
    }

    fn select(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.current = index;
        self.transcript = None;
        self.revision += 1;
        let revision = self.revision;
        cx.notify();
        let (Some(i), Some(source)) = (index, self.source.clone()) else {
            return;
        };
        let item = self.browser.rows[i].clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { source.read(&item).map_err(|error| error.to_string()) },
                )
                .await;
            let _ = this.update(cx, |view, cx| {
                // A slower read must not replace a more recent selection.
                if view.revision == revision {
                    view.transcript = Some(result);
                    view.refresh_messages(cx);
                }
            });
        })
        .detach();
    }

    fn folder(&mut self, export: bool, window: &mut Window, cx: &mut Context<Self>) {
        let title = if export {
            "选择 Markdown 保存目录"
        } else {
            "选择 .codex 或会话目录"
        };
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(title.into()),
        });
        self.busy = Some(title.into());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = picker
                .await
                .map_err(|e| e.to_string())
                .and_then(|result| result.map_err(|e| e.to_string()));
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = None;
                match result {
                    Ok(paths) => {
                        if let Some(folder) = paths.and_then(|mut paths| paths.pop()) {
                            if export {
                                view.export(folder, window, cx);
                            } else {
                                view.scan(Source::Local(folder), window, cx);
                            }
                        }
                    }
                    Err(error) => dialogs::report("无法打开目录选择器", error, window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        let items = self.browser.export_items(self.current);
        let options = self.options;
        self.busy = Some(format!("正在导出 {} 条记录…", items.len()));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let report = cx
                .background_spawn(async move { source.export(&items, &folder, options) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = None;
                let mut title = format!("已导出 {} 个文件", report.files.len());
                let mut details = report.errors;
                if !details.is_empty() {
                    title.push_str(&format!("，失败 {} 个", details.len()));
                }
                if report.skipped > 0 {
                    details.push(format!("已跳过 {} 行无效记录", report.skipped));
                }
                details.extend(report.files);
                dialogs::report(title, details.join("\n"), window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().is_dark();
        let busy = self.busy.is_some();
        let label = self
            .busy
            .clone()
            .or_else(|| self.source.as_ref().map(Source::label))
            .unwrap_or_default();
        h_flex()
            .size_full()
            .min_w_0()
            .pr_3()
            .gap_2()
            .child(
                h_flex()
                    .size_8()
                    .justify_center()
                    .rounded_lg()
                    .bg(cx.theme().primary)
                    .text_color(cx.theme().primary_foreground)
                    .child(Icon::new(Glyph::Terminal)),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Codex 会话提取器"),
            )
            .child(
                div()
                    .id("source")
                    .ml_2()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(label.clone())
                    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx)),
            )
            .child(self.toolbar_actions(dark, busy, cx))
    }

    fn toolbar_actions(&self, dark: bool, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .flex_shrink_0()
            // Keep Windows caption hit testing from swallowing button clicks.
            .when(cfg!(target_os = "windows"), |actions| actions.occlude())
            .when(matches!(self.source, Some(Source::Ssh(_))), |bar| {
                bar.child(
                    Button::new("local")
                        .small()
                        .ghost()
                        .label("返回本机")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.local(window, cx))),
                )
            })
            .child(
                Button::new("ssh")
                    .small()
                    .outline()
                    .icon(Glyph::Monitor)
                    .label("远程 SSH")
                    .disabled(busy)
                    .on_click(cx.listener(Self::ssh_dialog)),
            )
            .child(
                Button::new("choose")
                    .small()
                    .outline()
                    .icon(Glyph::FolderOpen)
                    .label("选择目录")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.folder(false, window, cx))),
            )
            .child(
                Button::new("refresh")
                    .small()
                    .ghost()
                    .icon(Glyph::RefreshCw)
                    .tooltip("刷新会话")
                    .disabled(busy)
                    .on_click(
                        cx.listener(|this, _, window, cx| match this.source.clone() {
                            Some(source) => this.scan(source, window, cx),
                            None => this.local(window, cx),
                        }),
                    ),
            )
            .child(
                Button::new("theme")
                    .small()
                    .ghost()
                    .icon(if dark { Glyph::Sun } else { Glyph::Moon })
                    .tooltip(if dark {
                        "切换到浅色模式"
                    } else {
                        "切换到深色模式"
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.appearance = None;
                        let mode = if cx.theme().is_dark() {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        };
                        theme::apply(mode, window, cx);
                    })),
            )
    }
}

impl Render for Extractor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .h(px(60.))
                    .bg(cx.theme().background)
                    .border_color(cx.theme().border)
                    .child(self.toolbar(cx)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.sidebar(cx))
                    .child(self.preview(cx)),
            )
    }
}
