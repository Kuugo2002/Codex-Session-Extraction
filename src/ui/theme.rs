use super::*;

pub(super) fn apply(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    Theme::change(mode, Some(window), cx);
    let fonts = cx.text_system().all_font_names();
    let family = [
        "Microsoft YaHei UI",
        "PingFang SC",
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
    ]
    .into_iter()
    .find(|name| fonts.iter().any(|font| font == name));
    Theme::update(cx, |theme| {
        if let Some(family) = family {
            theme.font_family = family.into();
        }
        let color = |light, dark| rgb(if mode.is_dark() { dark } else { light }).into();
        theme.background = color(0xffffff, 0x171d1c);
        theme.foreground = color(0x202e2a, 0xe3ede9);
        theme.border = color(0xe2e8e5, 0x303c38);
        theme.input = color(0xd7dfdb, 0x42514b);
        theme.muted = color(0xe9eeeb, 0x242e2b);
        theme.muted_foreground = color(0x586961, 0xa6b8b1);
        theme.primary = color(0x146456, 0x7edac1);
        theme.primary_foreground = color(0xffffff, 0x0e362d);
        theme.primary_hover = color(0x0b5044, 0x99e7d0);
        theme.primary_active = theme.primary_hover;
        theme.button_primary = theme.primary;
        theme.button_primary_foreground = theme.primary_foreground;
        theme.button_primary_hover = theme.primary_hover;
        theme.button_primary_active = theme.primary_active;
        theme.accent = color(0xdfeee8, 0x204339);
        theme.accent_foreground = color(0x105747, 0xaff3df);
        theme.ring = theme.primary;
        theme.table_head = theme.muted;
        theme.table_head_foreground = theme.foreground;
        theme.popover = theme.background;
        theme.popover_foreground = theme.foreground;
    });
}
