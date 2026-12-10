use iced::widget::{button, column, container, row, scrollable, space, text, text_input, toggler};
use iced::{Alignment, Element, Length, Padding};

use crate::app::{Message, MinKeyApp};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, ghost_button_style, primary_button_style,
    recessed_container_style, scrollable_style, secondary_button_style, text_input_style,
    toggler_style,
};
use crate::widgets::bento::{
    PillTone, bento_card, mono_font, semibold_font, status_pill, switch_row,
};

const DYNAMIC_VARS: [(&str, &str); 5] = [
    ("{{date}}", "Ngày"),
    ("{{date:YYYY-MM-DD}}", "ISO"),
    ("{{time}}", "Giờ"),
    ("{{clipboard}}", "Clipboard"),
    ("{{cursor}}", "Con trỏ"),
];

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let eng = app.engine();
    let snippets = &app.active_profile().snippets;

    // 1. Top Toolbar Card (Enable + UniKey Import/Export)
    let mut top_col = column![
        row![
            text("Gõ tắt & Biến động (Dynamic Snippets)")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            button(text("Nhập .txt UniKey").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetImportFileRequested)
                .style(secondary_button_style(p, 7.0)),
            button(text("Dán UniKey").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetTogglePastePanel)
                .style(secondary_button_style(p, 7.0)),
            button(text("Xuất .txt").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetExportFileRequested)
                .style(secondary_button_style(p, 7.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            switch_row(
                p,
                "Bật gõ tắt toàn hệ thống",
                "Tự bung cụm từ khi nhấn Space/Enter/dấu câu",
                eng.snippets_enabled,
                Message::SetSnippetsEnabled,
            ),
            switch_row(
                p,
                "Cho phép bung khi ở chế độ EN",
                "Vẫn dùng được gõ tắt khi đang tắt tiếng Việt",
                eng.snippets_in_english_mode,
                Message::SetSnippetsInEnglish,
            ),
        ]
        .spacing(8),
    ]
    .spacing(10);

    if app.snippet_paste_open {
        top_col = top_col.push(
            container(
                column![
                    text("Dán nội dung macro UniKey / EVKey (mỗi dòng dạng `từ_tắt:nội dung`)")
                        .size(11.5)
                        .color(p.text_secondary),
                    row![
                        text_input("vd: ko:không", &app.snippet_paste_text)
                            .on_input(Message::SnippetPasteTextChanged)
                            .on_submit(Message::SnippetImportPasted)
                            .size(12.5)
                            .padding(Padding::from([7, 10]))
                            .width(Length::Fill)
                            .style(text_input_style(p, 8.0)),
                        button(text("Nhập ngay").size(12.0).font(semibold_font()))
                            .padding(Padding::from([7, 12]))
                            .on_press(Message::SnippetImportPasted)
                            .style(primary_button_style(p, 8.0)),
                    ]
                    .spacing(8),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(10)
            .style(recessed_container_style(p, 10.0)),
        );
    }

    // 2. Add / Edit Snippet Form
    let is_editing = app.snippet_editing_trigger.is_some();
    let mut vars_row = row![text("Chèn biến động:").size(11.0).color(p.text_muted)]
        .spacing(5)
        .align_y(Alignment::Center);
    for (token, label) in DYNAMIC_VARS {
        vars_row = vars_row.push(
            button(text(format!("{label} {token}")).size(10.5).font(mono_font()))
                .padding(Padding::from([3, 7]))
                .on_press(Message::SnippetAppendVar(token))
                .style(secondary_button_style(p, 6.0)),
        );
    }

    let mut form_actions = row![
        toggler(app.snippet_case_sensitive)
            .label("Phân biệt HOA/thường")
            .size(17.0)
            .text_size(11.5)
            .on_toggle(Message::SnippetCaseSensitiveChanged)
            .style(toggler_style(p)),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if is_editing {
        form_actions = form_actions.push(
            button(text("Huỷ sửa").size(12.0))
                .padding(Padding::from([6, 12]))
                .on_press(Message::SnippetCancelEdit)
                .style(secondary_button_style(p, 8.0)),
        );
    }
    form_actions = form_actions.push(
        button(
            text(if is_editing {
                "Cập nhật gõ tắt"
            } else {
                "Lưu gõ tắt mới"
            })
            .size(12.0)
            .font(semibold_font()),
        )
        .padding(Padding::from([6, 14]))
        .on_press(Message::SnippetSave)
        .style(primary_button_style(p, 8.0)),
    );

    let form_card = bento_card(
        p,
        column![
            text(if is_editing {
                "Đang chỉnh sửa gõ tắt"
            } else {
                "Thêm mục gõ tắt mới"
            })
            .size(12.5)
            .font(semibold_font())
            .color(p.text_secondary),
            row![
                text_input("Từ tắt (vd: hnay)", &app.snippet_trigger)
                    .on_input(Message::SnippetTriggerChanged)
                    .size(12.5)
                    .padding(Padding::from([7, 10]))
                    .width(Length::FillPortion(24))
                    .style(text_input_style(p, 8.0)),
                text_input("Nội dung thay thế (hỗ trợ {{date}}, {{clipboard}}...)", &app.snippet_expansion)
                    .on_input(Message::SnippetExpansionChanged)
                    .on_submit(Message::SnippetSave)
                    .size(12.5)
                    .padding(Padding::from([7, 10]))
                    .width(Length::FillPortion(54))
                    .style(text_input_style(p, 8.0)),
                text_input("Nhóm", &app.snippet_category)
                    .on_input(Message::SnippetCategoryChanged)
                    .size(12.5)
                    .padding(Padding::from([7, 10]))
                    .width(Length::FillPortion(22))
                    .style(text_input_style(p, 8.0)),
            ]
            .spacing(8),
            vars_row,
            form_actions,
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 3. Searchable Snippet List
    let query = app.snippet_search.trim().to_ascii_lowercase();
    let mut rows_col = column![].spacing(6).width(Length::Fill);
    let mut count = 0usize;

    for entry in snippets {
        if !query.is_empty()
            && !entry.trigger.to_ascii_lowercase().contains(&query)
            && !entry.expansion.to_ascii_lowercase().contains(&query)
            && !entry.category.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        count += 1;
        let trig_toggle = entry.trigger.clone();
        let trig_edit = entry.trigger.clone();
        let trig_del = entry.trigger.clone();

        let item = container(
            row![
                toggler(entry.enabled)
                    .size(16.5)
                    .on_toggle(move |v| Message::SnippetToggleEnabled(trig_toggle.clone(), v))
                    .style(toggler_style(p)),
                status_pill(p, PillTone::Accent, entry.trigger.clone()),
                column![
                    text(entry.expansion.as_str())
                        .size(12.5)
                        .color(p.text_primary),
                    text(format!(
                        "{}{}",
                        if entry.category.is_empty() {
                            "Chung"
                        } else {
                            entry.category.as_str()
                        },
                        if entry.case_sensitive {
                            " · Phân biệt hoa/thường"
                        } else {
                            ""
                        }
                    ))
                    .size(10.5)
                    .color(p.text_muted),
                ]
                .spacing(1)
                .width(Length::Fill),
                button(text("Sửa").size(11.5))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::SnippetStartEdit(trig_edit))
                    .style(ghost_button_style(p, 6.0)),
                button(icon(IconKind::Trash, 13.0, p.err))
                    .padding(Padding::from([5, 7]))
                    .on_press(Message::SnippetDelete(trig_del))
                    .style(danger_button_style(p, 6.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 12]))
        .style(recessed_container_style(p, 10.0));

        rows_col = rows_col.push(item);
    }

    if count == 0 {
        rows_col = rows_col.push(
            container(
                text("Không tìm thấy mục gõ tắt nào phù hợp.")
                    .size(12.0)
                    .color(p.text_muted),
            )
            .width(Length::Fill)
            .padding(18)
            .align_x(Alignment::Center)
            .style(recessed_container_style(p, 10.0)),
        );
    }

    let list_card = bento_card(
        p,
        column![
            row![
                text(format!("Danh sách gõ tắt ({count})"))
                    .size(12.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                space::horizontal(),
                text_input("Tìm từ tắt hoặc nội dung...", &app.snippet_search)
                    .on_input(Message::SnippetSearchChanged)
                    .size(12.0)
                    .padding(Padding::from([5, 10]))
                    .width(Length::Fixed(240.0))
                    .style(text_input_style(p, 8.0)),
            ]
            .align_y(Alignment::Center),
            rows_col,
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    scrollable(
        column![
            bento_card(p, top_col).width(Length::Fill),
            form_card,
            list_card,
        ]
        .spacing(12)
        .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(scrollable_style(p))
    .into()
}
