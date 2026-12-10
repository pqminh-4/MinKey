use std::collections::BTreeMap;

use iced::widget::{
    button, column, container, image as iced_image, pick_list, row, scrollable, space, text,
    text_input,
};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minkey_platform_win::AppInputRule;

use crate::app::{AppRuleOpt, Message, MinKeyApp};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, pick_list_menu_style, pick_list_style,
    primary_button_style, recessed_container_style, scrollable_style, secondary_button_style,
    text_input_style,
};
use crate::widgets::bento::{
    PillTone, bento_card, mono_font, semibold_font, status_pill, switch_row,
};

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let plat = app.platform();

    // 1. Top Smart Per-App / HUD / Game Mode switches
    let top_controls = bento_card(
        p,
        column![
            row![
                text("Tự động hoá theo Ứng dụng")
                    .size(13.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                button(
                    row![
                        icon(IconKind::CaretHud, 13.0, p.text_primary),
                        text("Xem thử Floating HUD").size(12.0),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([6, 11]))
                .on_press(Message::PreviewFloatingHud)
                .style(secondary_button_style(p, 8.0)),
            ]
            .align_y(Alignment::Center),
            row![
                switch_row(
                    p,
                    "Nhớ VI/EN từng ứng dụng",
                    "Tự khôi phục ngôn ngữ khi đổi cửa sổ",
                    plat.smart_per_app_enabled,
                    Message::SetSmartPerApp,
                ),
                switch_row(
                    p,
                    "Tạm ngưng khi chơi Game",
                    "Tự bypass khi app chạy toàn màn hình",
                    plat.game_fullscreen_bypass,
                    Message::SetGameBypass,
                ),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 2. Add Custom Rule + Search Row
    let add_bar = bento_card(
        p,
        column![
            row![
                text_input("Thêm ứng dụng (vd: code.exe, valorant.exe)...", &app.new_app_exe)
                    .on_input(Message::NewAppExeChanged)
                    .on_submit(Message::AddPerAppRule)
                    .size(12.5)
                    .padding(Padding::from([7, 10]))
                    .width(Length::FillPortion(46))
                    .style(text_input_style(p, 8.0)),
                pick_list(
                    &AppRuleOpt::ALL[..],
                    Some(app.new_app_rule),
                    Message::NewAppRuleChanged,
                )
                .text_size(12.0)
                .padding(Padding::from([7, 10]))
                .width(Length::FillPortion(34))
                .style(pick_list_style(p))
                .menu_style(pick_list_menu_style(p)),
                button(
                    row![
                        icon(IconKind::Plus, 13.0, p.text_on_accent),
                        text("Thêm quy tắc").size(12.0).font(semibold_font()),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([7, 12]))
                .on_press(Message::AddPerAppRule)
                .style(primary_button_style(p, 8.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text_input("Lọc danh sách ứng dụng...", &app.app_filter)
                .on_input(Message::AppFilterChanged)
                .size(12.0)
                .padding(Padding::from([6, 10]))
                .width(Length::Fill)
                .style(text_input_style(p, 8.0)),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 3. Merge configured rules + recently detected foreground apps
    let mut merged: BTreeMap<String, (Option<String>, AppInputRule, bool, bool)> = BTreeMap::new();
    for (exe, &rule) in &plat.per_app_rules {
        merged.insert(exe.to_ascii_lowercase(), (None, rule, true, false));
    }
    for recent in &app.recent_apps {
        if recent.exe_name.is_empty() {
            continue;
        }
        let key = recent.exe_name.to_ascii_lowercase();
        let is_fg = app
            .current_app
            .exe_name
            .eq_ignore_ascii_case(&recent.exe_name);
        merged
            .entry(key)
            .and_modify(|e| {
                if !recent.window_title.is_empty() {
                    e.0 = Some(recent.window_title.clone());
                }
                e.3 = is_fg;
            })
            .or_insert((
                if recent.window_title.is_empty() {
                    None
                } else {
                    Some(recent.window_title.clone())
                },
                AppInputRule::RememberLast,
                false,
                is_fg,
            ));
    }

    let filter = app.app_filter.trim().to_ascii_lowercase();
    let mut list_col = column![].spacing(6).width(Length::Fill);
    let mut visible_count = 0usize;

    for (exe, (title_opt, rule, has_explicit_rule, is_fg)) in merged {
        if !filter.is_empty()
            && !exe.contains(&filter)
            && !title_opt
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&filter)
        {
            continue;
        }
        visible_count += 1;

        let icon_el: Element<'a, Message> = if let Some(handle) = app.app_icons.get(&exe) {
            iced_image(handle.clone())
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .into()
        } else {
            let initial = exe
                .chars()
                .next()
                .unwrap_or('A')
                .to_ascii_uppercase()
                .to_string();
            container(text(initial).size(12.0).font(semibold_font()).color(p.accent_text))
                .width(Length::Fixed(26.0))
                .height(Length::Fixed(26.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.accent_soft)),
                    border: Border {
                        radius: 7.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into()
        };

        let mut name_row = row![
            text(exe.clone())
                .size(12.5)
                .font(mono_font())
                .color(p.text_primary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if is_fg {
            name_row = name_row.push(status_pill(p, PillTone::Ok, "Đang mở"));
        }

        let sub_text = title_opt
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Quy tắc thủ công".to_string());
        let short_sub: String = sub_text.chars().take(48).collect();

        let exe_for_rule = exe.clone();
        let rule_picker = pick_list(
            &AppRuleOpt::ALL[..],
            Some(AppRuleOpt(rule)),
            move |opt| Message::SetPerAppRule(exe_for_rule.clone(), opt),
        )
        .text_size(11.5)
        .padding(Padding::from([5, 8]))
        .width(Length::Fixed(185.0))
        .style(pick_list_style(p))
        .menu_style(pick_list_menu_style(p));

        let mut row_item = row![
            icon_el,
            column![name_row, text(short_sub).size(11.0).color(p.text_muted)]
                .spacing(2)
                .width(Length::Fill),
            rule_picker,
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if has_explicit_rule {
            row_item = row_item.push(
                button(icon(IconKind::Trash, 13.0, p.err))
                    .padding(Padding::from([6, 8]))
                    .on_press(Message::RemovePerAppRule(exe))
                    .style(danger_button_style(p, 7.0)),
            );
        }

        list_col = list_col.push(
            container(row_item)
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(recessed_container_style(p, 10.0)),
        );
    }

    if visible_count == 0 {
        list_col = list_col.push(
            container(
                text("Chưa có ứng dụng nào khớp bộ lọc. Hãy chuyển qua một vài cửa sổ khác hoặc thêm quy tắc .exe ở trên.")
                    .size(12.0)
                    .color(p.text_muted),
            )
            .width(Length::Fill)
            .padding(20)
            .align_x(Alignment::Center)
            .style(recessed_container_style(p, 10.0)),
        );
    }

    let list_card = bento_card(
        p,
        column![
            row![
                text(format!("Danh sách ứng dụng ({visible_count})"))
                    .size(12.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                space::horizontal(),
                text("Tự động quét icon thực tế của từng .exe")
                    .size(11.0)
                    .color(p.text_muted),
            ],
            list_col,
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    scrollable(
        column![top_controls, add_bar, list_card]
            .spacing(12)
            .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(scrollable_style(p))
    .into()
}
