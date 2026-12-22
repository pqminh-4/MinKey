use std::collections::BTreeSet;

use iced::widget::{
    button, column, container, row, scrollable, space, text, text_editor, text_input, toggler,
};
use iced::{Alignment, Element, Length, Padding};
use minkey_core::{SnippetContext, SnippetEntry, SnippetStore};

use crate::app::{Message, MinKeyApp, editor_text_trimmed_end_nl};
use crate::i18n::tr;
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, ghost_button_style, primary_button_style,
    recessed_container_style, scrollable_style, secondary_button_style, text_editor_style,
    text_input_style, toggler_style,
};
use crate::widgets::bento::{
    PillTone, bento_card, mono_font, regular_font, semibold_font, status_pill, switch_row,
};

const DYNAMIC_VARS_VI: [(&str, &str); 7] = [
    ("{{date}}", "Ngày"),
    ("{{date:YYYY-MM-DD}}", "Ngày ISO"),
    ("{{datetime}}", "Ngày+Giờ"),
    ("{{weekday}}", "Thứ"),
    ("{{time}}", "Giờ"),
    ("{{clipboard}}", "Clipboard"),
    ("{{cursor}}", "Con trỏ"),
];

const DYNAMIC_VARS_EN: [(&str, &str); 7] = [
    ("{{date}}", "Date"),
    ("{{date:YYYY-MM-DD}}", "ISO Date"),
    ("{{datetime}}", "Date+Time"),
    ("{{weekday}}", "Weekday"),
    ("{{time}}", "Time"),
    ("{{clipboard}}", "Clipboard"),
    ("{{cursor}}", "Cursor"),
];

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let eng = app.engine();
    let plat = app.platform();
    let snippets = &app.active_profile().snippets;
    let is_vi = app.ui_is_vi();

    // 1. Top Toolbar Card
    let mut top_col = column![
        row![
            text(tr(
                is_vi,
                "Gõ tắt & Biến động (Dynamic Snippets)",
                "Dynamic Snippets & Text Expansion",
            ))
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            space::horizontal(),
            button(text(tr(is_vi, "Nhập .txt UniKey", "Import UniKey .txt")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetImportFileRequested)
                .style(secondary_button_style(p, 7.0)),
            button(text(tr(is_vi, "Dán nhiều dòng", "Batch Paste")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetTogglePastePanel)
                .style(secondary_button_style(p, 7.0)),
            button(text(tr(is_vi, "Xuất .txt", "Export .txt")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::SnippetExportFileRequested)
                .style(secondary_button_style(p, 7.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            switch_row(
                p,
                tr(is_vi, "Bật gõ tắt toàn hệ thống", "Enable System-Wide Macros"),
                tr(
                    is_vi,
                    "Tự bung khi nhấn Space/Enter/dấu câu · Nhấn Backspace ngay để hoàn tác",
                    "Expands on Space/Enter/punctuation · Press Backspace right after to undo",
                ),
                eng.snippets_enabled,
                Message::SetSnippetsEnabled,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Cho phép bung khi ở chế độ EN",
                    "Expand in English Mode Too",
                ),
                tr(
                    is_vi,
                    "Vẫn dùng được gõ tắt khi đang tắt tiếng Việt · Hỗ trợ kéo-thả tệp .txt vào cửa sổ",
                    "Keep macros active in EN mode · Supports drag-and-drop `.txt` import",
                ),
                eng.snippets_in_english_mode,
                Message::SetSnippetsInEnglish,
            ),
        ]
        .spacing(8),
        switch_row(
            p,
            tr(
                is_vi,
                "Dùng Shift+Enter cho gõ tắt nhiều dòng trong ứng dụng Chat",
                "Use Shift+Enter for Multi-line Macros in Chat Apps",
            ),
            tr(
                is_vi,
                "Tránh tự gửi tin nhắn giữa chừng khi bung mẫu chữ ký nhiều dòng trên Discord, Slack, Zalo, Teams, Telegram...",
                "Prevents premature message send when expanding multi-line templates in Discord, Slack, Zalo, Teams, Telegram...",
            ),
            plat.snippet_multiline_shift_enter,
            Message::SetSnippetMultilineShiftEnter,
        ),
    ]
    .spacing(10);

    if app.snippet_paste_open {
        top_col = top_col.push(
            container(
                column![
                    row![
                        text(tr(
                            is_vi,
                            "Dán nhiều dòng macro UniKey / EVKey (mỗi dòng dạng `từ_tắt:nội dung`)",
                            "Paste UniKey / EVKey macros (one `trigger:expansion` per line)",
                        ))
                        .size(11.5)
                        .color(p.text_secondary),
                        space::horizontal(),
                        button(
                            text(tr(is_vi, "Nhập ngay", "Import Now"))
                                .size(11.5)
                                .font(semibold_font()),
                        )
                        .padding(Padding::from([5, 12]))
                        .on_press(Message::SnippetImportPasted)
                        .style(primary_button_style(p, 8.0)),
                    ]
                    .align_y(Alignment::Center),
                    text_editor(&app.snippet_paste_content)
                        .placeholder(tr(
                            is_vi,
                            "vd:\nko:không\ndc:được\nvn:Việt Nam",
                            "e.g.:\nko:không\ndc:được\nvn:Việt Nam",
                        ))
                        .on_action(Message::SnippetPasteAction)
                        .height(Length::Fixed(96.0))
                        .size(12.0)
                        .padding(Padding::from([8, 10]))
                        .style(text_editor_style(p, 8.0)),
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
    let vars = if is_vi {
        &DYNAMIC_VARS_VI
    } else {
        &DYNAMIC_VARS_EN
    };
    let mut vars_row = row![
        text(tr(is_vi, "Biến:", "Vars:"))
            .size(11.0)
            .color(p.text_muted)
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    for &(token, label) in vars {
        vars_row = vars_row.push(
            button(text(label).size(10.5).font(mono_font()))
                .padding(Padding::from([3, 7]))
                .on_press(Message::SnippetAppendVar(token))
                .style(secondary_button_style(p, 6.0)),
        );
    }

    let current_expansion = editor_text_trimmed_end_nl(&app.snippet_expansion_content);
    let preview_str = if current_expansion.contains("{{") {
        let mut store = SnippetStore::new();
        store.upsert(SnippetEntry {
            trigger: "__preview__".to_string(),
            expansion: current_expansion.clone(),
            category: String::new(),
            enabled: true,
            case_sensitive: false,
        });
        let ctx = SnippetContext {
            timestamp: chrono::Local::now(),
            clipboard_text: tr(is_vi, "[Nội dung Clipboard]", "[Clipboard Text]").to_string(),
        };
        store
            .expand("__preview__", &ctx)
            .map(|e| e.text.replace('\n', " ↵ "))
    } else {
        None
    };

    let mut form_actions = row![
        toggler(app.snippet_case_sensitive)
            .label(tr(is_vi, "Phân biệt HOA/thường", "Case-sensitive"))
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
            button(text(tr(is_vi, "Huỷ sửa", "Cancel Edit")).size(12.0))
                .padding(Padding::from([6, 12]))
                .on_press(Message::SnippetCancelEdit)
                .style(secondary_button_style(p, 8.0)),
        );
    }
    form_actions = form_actions.push(
        button(
            text(if is_editing {
                tr(is_vi, "Cập nhật gõ tắt", "Update Macro")
            } else {
                tr(is_vi, "Lưu gõ tắt mới", "Save New Macro")
            })
            .size(12.0)
            .font(semibold_font()),
        )
        .padding(Padding::from([6, 14]))
        .on_press(Message::SnippetSave)
        .style(primary_button_style(p, 8.0)),
    );

    let mut form_col = column![
        text(if is_editing {
            tr(is_vi, "Đang chỉnh sửa gõ tắt", "Editing Macro")
        } else {
            tr(
                is_vi,
                "Thêm mục gõ tắt mới (hỗ trợ nhiều dòng & ký tự đặc biệt như /sig, ;mail)",
                "Add New Macro (supports multi-line text & symbols like /sig, ;mail)",
            )
        })
        .size(12.5)
        .font(semibold_font())
        .color(p.text_secondary),
        row![
            text_input(
                tr(is_vi, "Từ tắt (vd: hnay, /sig)", "Trigger (e.g. hnay, /sig)"),
                &app.snippet_trigger,
            )
            .on_input(Message::SnippetTriggerChanged)
            .size(12.5)
            .padding(Padding::from([7, 10]))
            .width(Length::FillPortion(35))
            .style(text_input_style(p, 8.0)),
            text_input(
                tr(
                    is_vi,
                    "Nhóm (vd: Công việc, Email)",
                    "Category (e.g. Work, Email)",
                ),
                &app.snippet_category,
            )
            .on_input(Message::SnippetCategoryChanged)
            .size(12.5)
            .padding(Padding::from([7, 10]))
            .width(Length::FillPortion(65))
            .style(text_input_style(p, 8.0)),
        ]
        .spacing(8),
        text_editor(&app.snippet_expansion_content)
            .placeholder(tr(
                is_vi,
                "Nội dung thay thế (hỗ trợ xuống dòng, {{date}}, {{datetime}}, {{weekday}}, {{clipboard}}, {{cursor}})...",
                "Replacement text (supports multi-line, {{date}}, {{datetime}}, {{weekday}}, {{clipboard}}, {{cursor}})...",
            ))
            .on_action(Message::SnippetExpansionAction)
            .height(Length::Fixed(72.0))
            .size(12.5)
            .padding(Padding::from([7, 10]))
            .style(text_editor_style(p, 8.0)),
        scrollable(vars_row)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .style(scrollable_style(p)),
    ]
    .spacing(8);

    if let Some(preview) = preview_str {
        form_col = form_col.push(
            container(
                row![
                    status_pill(p, PillTone::Ok, tr(is_vi, "Xem trước", "Preview")),
                    text(preview).size(11.5).color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 10]))
            .style(recessed_container_style(p, 8.0)),
        );
    }
    form_col = form_col.push(form_actions);

    let form_card = bento_card(p, form_col).width(Length::Fill);

    // 3. Category Filter Bar + Searchable Snippet List
    let default_cat = tr(is_vi, "Chung", "General");
    let mut categories: BTreeSet<String> = BTreeSet::new();
    for s in snippets {
        let c = if s.category.trim().is_empty() {
            default_cat.to_string()
        } else {
            s.category.trim().to_string()
        };
        categories.insert(c);
    }

    let mut cat_row = row![category_chip(
        p,
        tr(is_vi, "Tất cả", "All"),
        app.snippet_category_filter.is_none(),
        Message::SnippetCategoryFilterChanged(None),
    )]
    .spacing(5)
    .align_y(Alignment::Center);
    for cat in categories {
        let active = app
            .snippet_category_filter
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case(&cat));
        cat_row = cat_row.push(category_chip(
            p,
            cat.clone(),
            active,
            Message::SnippetCategoryFilterChanged(Some(cat)),
        ));
    }

    let query = app.snippet_search.trim().to_ascii_lowercase();
    let mut rows_col = column![].spacing(6).width(Length::Fill);
    let mut count = 0usize;

    for entry in snippets {
        let entry_cat = if entry.category.trim().is_empty() {
            default_cat
        } else {
            entry.category.trim()
        };
        if let Some(ref cat_filter) = app.snippet_category_filter
            && !entry_cat.eq_ignore_ascii_case(cat_filter)
        {
            continue;
        }
        if !query.is_empty()
            && !entry.trigger.to_ascii_lowercase().contains(&query)
            && !entry.expansion.to_ascii_lowercase().contains(&query)
            && !entry_cat.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        count += 1;
        let trig_toggle = entry.trigger.clone();
        let trig_edit = entry.trigger.clone();
        let trig_del = entry.trigger.clone();

        let single_line_preview = entry.expansion.replace('\n', " ↵ ");

        let item = container(
            row![
                toggler(entry.enabled)
                    .size(16.5)
                    .on_toggle(move |v| Message::SnippetToggleEnabled(trig_toggle.clone(), v))
                    .style(toggler_style(p)),
                status_pill(p, PillTone::Accent, entry.trigger.clone()),
                column![
                    text(single_line_preview).size(12.5).color(p.text_primary),
                    text(format!(
                        "{}{}",
                        entry_cat,
                        if entry.case_sensitive {
                            tr(is_vi, " · Phân biệt hoa/thường", " · Case-sensitive")
                        } else {
                            ""
                        }
                    ))
                    .size(10.5)
                    .color(p.text_muted),
                ]
                .spacing(1)
                .width(Length::Fill),
                button(text(tr(is_vi, "Sửa", "Edit")).size(11.5))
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
                text(tr(
                    is_vi,
                    "Không tìm thấy mục gõ tắt nào phù hợp.",
                    "No matching macros found.",
                ))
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
                text(if is_vi {
                    format!("Danh sách gõ tắt ({count})")
                } else {
                    format!("Macros ({count})")
                })
                .size(12.5)
                .font(semibold_font())
                .color(p.text_secondary),
                space::horizontal(),
                button(text(tr(is_vi, "Khôi phục mặc định", "Restore Defaults")).size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::SnippetResetDefaults)
                    .style(secondary_button_style(p, 7.0)),
                text_input(
                    tr(
                        is_vi,
                        "Tìm từ tắt hoặc nội dung...",
                        "Search triggers or text...",
                    ),
                    &app.snippet_search,
                )
                .on_input(Message::SnippetSearchChanged)
                .size(12.0)
                .padding(Padding::from([5, 10]))
                .width(Length::Fixed(210.0))
                .style(text_input_style(p, 8.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            scrollable(cat_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .width(Length::Fill)
                .style(scrollable_style(p)),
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
        .padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 8.0,
            left: 0.0,
        }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(scrollable_style(p))
    .into()
}

fn category_chip<'a>(
    p: PaletteTokens,
    label: impl Into<String>,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    button(text(label.into()).size(11.0).font(if active {
        semibold_font()
    } else {
        regular_font()
    }))
    .padding(Padding::from([4, 10]))
    .on_press(on_press)
    .style(if active {
        Box::new(primary_button_style(p, 999.0))
            as Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>
    } else {
        Box::new(secondary_button_style(p, 999.0))
    })
    .into()
}
