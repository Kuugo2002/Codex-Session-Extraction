use super::*;
use crate::remote::{self, Remote};
use gpui_kit::component::dialog::DialogFooter;
use std::cell::Cell;

pub(super) fn report(title: impl Into<String>, details: String, window: &mut Window, cx: &mut App) {
    let title = title.into();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .centered()
            .w(px(540.))
            .child(
                div()
                    .id("report")
                    .max_h(px(320.))
                    .text_sm()
                    .child(
                        gpui_kit::component::label::Label::new(details.clone())
                            .selectable(true)
                            .w_full()
                            .whitespace_normal(),
                    )
                    .overflow_y_scrollbar(),
            )
            .footer(
                DialogFooter::new().child(
                    Button::new("dismiss")
                        .primary()
                        .label("关闭")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

impl Extractor {
    pub(super) fn ssh_dialog(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = self.host.clone();
        let directory = self.directory.clone();
        let hosts = remote::ssh_hosts();
        let view = cx.weak_entity();
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) { host.focus_handle(cx).focus(window, cx); }
            let view = view.clone();
            let connect = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| {
                    let host = this.host.read(cx).value().trim().to_owned();
                    if host.is_empty() {
                        this.host.focus_handle(cx).focus(window, cx);
                        return false;
                    }
                    let directory = this.directory.read(cx).value().trim().to_owned();
                    this.scan(Source::Ssh(Remote { host, directory }), window, cx);
                    true
                }).unwrap_or(false)
            };
            dialog.title("读取远程会话").centered().w(px(460.))
                .child(v_flex().gap_2().text_sm()
                    .child("SSH 主机")
                    .child(h_flex().gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&host)))
                        .when(!hosts.is_empty(), |row| {
                            let hosts = hosts.clone();
                            let input = host.clone();
                            row.child(Button::new("hosts").outline().label("已配置主机")
                                .icon(Glyph::ChevronDown).dropdown_menu(move |menu, _, _| {
                                    let mut menu = menu.scrollable(true).max_h(px(260.));
                                    for name in &hosts {
                                        let input = input.clone();
                                        let name = name.clone();
                                        menu = menu.item(PopupMenuItem::new(name.clone())
                                            .on_click(move |_, window, cx| input.update(cx, |input, cx| {
                                                input.set_value(name.clone(), window, cx);
                                            })));
                                    }
                                    menu
                                }))
                        }))
                    .child(div().mt_2().child("远程 Codex 目录（可选）"))
                    .child(Input::new(&directory))
                    .child(div().text_color(cx.theme().muted_foreground)
                        .child("使用本机 SSH 配置和密钥。远程电脑需安装 Python 3，首次连接请先在终端确认主机指纹。")))
                .on_ok(connect.clone())
                .footer(DialogFooter::new()
                    .child(Button::new("cancel").outline().label("取消")
                        .on_click(|_, window, cx| window.close_dialog(cx)))
                    .child(Button::new("connect").primary().label("连接并读取")
                        .on_click(move |event, window, cx| {
                            if connect(event, window, cx) { window.close_dialog(cx); }
                        })))
        });
    }
}
