use std::path::PathBuf;

use iced::Task;
use iced::widget::text_editor;
use minkey_core::{SnippetEntry, SnippetStore};

use crate::i18n::tr;

use super::MinKeyApp;
use super::messages::{
    MAX_SNIPPET_IMPORT_BYTES, Message, NavTab, ToastTone, decode_text_bytes_utf8_or_utf16,
    editor_text_trimmed_end_nl,
};

impl MinKeyApp {
    pub(super) fn handle_file_dropped(&mut self, path: PathBuf) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "txt" {
            return self.show_toast(
                ToastTone::Warn,
                tr(
                    is_vi,
                    "Chỉ hỗ trợ kéo-thả tệp gõ tắt UniKey / EVKey định dạng `.txt`.",
                    "Only UniKey / EVKey macro `.txt` files can be dropped here.",
                ),
            );
        }
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("snippets.txt")
            .to_string();
        // Read asynchronously off the UI thread so large/network files never freeze rendering!
        Task::perform(
            async move {
                let res = tokio::task::spawn_blocking(move || {
                    let meta =
                        std::fs::metadata(&path).map_err(|e| format!("Không thể đọc tệp: {e}"))?;
                    if meta.len() > MAX_SNIPPET_IMPORT_BYTES as u64 {
                        return Err("Tệp kéo-thả vượt quá giới hạn an toàn 2 MB.".to_string());
                    }
                    let bytes =
                        std::fs::read(&path).map_err(|e| format!("Không thể đọc tệp: {e}"))?;
                    decode_text_bytes_utf8_or_utf16(&bytes)
                })
                .await
                .unwrap_or_else(|e| Err(format!("Lỗi đọc tệp nền: {e}")));
                (fname, res)
            },
            |(fname, res)| Message::FileDroppedLoaded(fname, res),
        )
    }

    pub(super) fn import_unikey_content(
        &mut self,
        content: &str,
        source_label: &str,
    ) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let mut tmp = SnippetStore::new();
        tmp.set_entries(self.store.active_profile().snippets.clone());
        let count = tmp.import_unikey_format(content);
        self.store.active_profile_mut().snippets = tmp.entries().to_vec();
        self.sync_snippets_and_save();
        self.show_toast(
            ToastTone::Ok,
            if is_vi {
                format!("Đã nhập {count} mục gõ tắt từ {source_label}.")
            } else {
                format!("Imported {count} macros from {source_label}.")
            },
        )
    }

    pub(super) fn handle_snippets_message(&mut self, message: Message) -> Option<Task<Message>> {
        let is_vi = self.ui_is_vi();
        let task = match message {
            Message::FileDroppedLoaded(fname, res) => match res {
                Ok(content) => {
                    self.active_tab = NavTab::Snippets;
                    self.sync_telemetry_flag();
                    self.import_unikey_content(&content, &fname)
                }
                Err(e) => self.show_toast(ToastTone::Err, e),
            },
            Message::SnippetSearchChanged(s) => {
                self.snippet_search = s;
                Task::none()
            }
            Message::SnippetCategoryFilterChanged(cat) => {
                self.snippet_category_filter = cat;
                Task::none()
            }
            Message::SnippetTriggerChanged(s) => {
                self.snippet_trigger = s;
                Task::none()
            }
            Message::SnippetExpansionAction(action) => {
                self.snippet_expansion_content.perform(action);
                Task::none()
            }
            Message::SnippetCategoryChanged(s) => {
                self.snippet_category = s;
                Task::none()
            }
            Message::SnippetCaseSensitiveChanged(v) => {
                self.snippet_case_sensitive = v;
                Task::none()
            }
            Message::SnippetAppendVar(var) => {
                let mut current = editor_text_trimmed_end_nl(&self.snippet_expansion_content);
                current.push_str(var);
                self.snippet_expansion_content = text_editor::Content::with_text(&current);
                Task::none()
            }
            Message::SnippetSave => {
                let trigger = self.snippet_trigger.trim().to_string();
                let expansion = editor_text_trimmed_end_nl(&self.snippet_expansion_content);
                if trigger.is_empty() || expansion.trim().is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Cần nhập cả từ viết tắt và nội dung thay thế.",
                            "Both shortcut trigger and replacement text are required.",
                        ),
                    ));
                }
                let category = if self.snippet_category.trim().is_empty() {
                    tr(is_vi, "Tuỳ chỉnh", "Custom").to_string()
                } else {
                    self.snippet_category.trim().to_string()
                };
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let keep_enabled = if let Some(old) = self.snippet_editing_trigger.take() {
                    if old != trigger {
                        tmp.remove(&old);
                    }
                    self.snippet_editing_enabled
                } else {
                    true
                };
                tmp.upsert(SnippetEntry {
                    trigger: trigger.clone(),
                    expansion,
                    category,
                    enabled: keep_enabled,
                    case_sensitive: self.snippet_case_sensitive,
                });
                self.store.active_profile_mut().snippets = tmp.entries().to_vec();
                self.snippet_trigger.clear();
                self.snippet_expansion_content = text_editor::Content::new();
                self.snippet_category.clear();
                self.snippet_case_sensitive = false;
                self.snippet_editing_enabled = true;
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu gõ tắt \"{trigger}\".")
                    } else {
                        format!("Saved macro \"{trigger}\".")
                    },
                )
            }
            Message::SnippetCancelEdit => {
                self.clear_snippet_editor_state();
                Task::none()
            }
            Message::SnippetStartEdit(trigger) => {
                if let Some(entry) = self
                    .store
                    .active_profile()
                    .snippets
                    .iter()
                    .find(|e| e.trigger == trigger)
                    .cloned()
                {
                    self.snippet_editing_trigger = Some(entry.trigger.clone());
                    self.snippet_editing_enabled = entry.enabled;
                    self.snippet_trigger = entry.trigger;
                    self.snippet_expansion_content =
                        text_editor::Content::with_text(&entry.expansion);
                    self.snippet_category = entry.category;
                    self.snippet_case_sensitive = entry.case_sensitive;
                }
                Task::none()
            }
            Message::SnippetToggleEnabled(trigger, enabled) => {
                if let Some(e) = self
                    .store
                    .active_profile_mut()
                    .snippets
                    .iter_mut()
                    .find(|s| s.trigger == trigger)
                {
                    e.enabled = enabled;
                }
                if self.snippet_editing_trigger.as_deref() == Some(trigger.as_str()) {
                    self.snippet_editing_enabled = enabled;
                }
                self.sync_snippets_and_save();
                Task::none()
            }
            Message::SnippetDelete(trigger) => {
                self.store
                    .active_profile_mut()
                    .snippets
                    .retain(|s| s.trigger != trigger);
                if self.snippet_editing_trigger.as_deref() == Some(trigger.as_str()) {
                    self.clear_snippet_editor_state();
                }
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Info,
                    if is_vi {
                        format!("Đã xoá gõ tắt \"{trigger}\".")
                    } else {
                        format!("Deleted macro \"{trigger}\".")
                    },
                )
            }
            Message::SnippetResetDefaults => {
                self.store.active_profile_mut().snippets =
                    SnippetStore::with_defaults().entries().to_vec();
                self.snippet_category_filter = None;
                self.clear_snippet_editor_state();
                self.sync_snippets_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục bộ gõ tắt mặc định.",
                        "Default macros restored.",
                    ),
                )
            }
            Message::SnippetTogglePastePanel => {
                self.snippet_paste_open = !self.snippet_paste_open;
                Task::none()
            }
            Message::SnippetPasteAction(action) => {
                self.snippet_paste_content.perform(action);
                Task::none()
            }
            Message::SnippetImportPasted => {
                let raw = self.snippet_paste_content.text();
                if raw.trim().is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy dán ít nhất 1 dòng `từ_tắt:nội dung` trước khi nhập.",
                            "Paste at least one `trigger:expansion` line before importing.",
                        ),
                    ));
                }
                self.snippet_paste_content = text_editor::Content::new();
                self.snippet_paste_open = false;
                self.import_unikey_content(&raw, tr(is_vi, "khung dán UniKey", "UniKey paste box"))
            }
            Message::SnippetImportFileRequested => {
                let title = tr(
                    is_vi,
                    "Nhập tệp gõ tắt UniKey / EVKey",
                    "Import UniKey / EVKey Macro File",
                );
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter("UniKey Macro", &["txt"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let bytes = file.read().await;
                        if bytes.len() > MAX_SNIPPET_IMPORT_BYTES {
                            return Err("Tệp vượt quá giới hạn an toàn 2 MB.".to_string());
                        }
                        decode_text_bytes_utf8_or_utf16(&bytes)
                    },
                    Message::SnippetImportFileLoaded,
                )
            }
            Message::SnippetImportFileLoaded(res) => match res {
                Ok(content) => {
                    self.import_unikey_content(&content, tr(is_vi, "tệp UniKey", "UniKey file"))
                }
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::SnippetExportFileRequested => {
                let mut tmp = SnippetStore::new();
                tmp.set_entries(self.store.active_profile().snippets.clone());
                let exported = tmp.export_unikey_format();
                let title = tr(
                    is_vi,
                    "Xuất tệp gõ tắt chuẩn UniKey",
                    "Export UniKey Macro File",
                );
                let ok_msg = tr(
                    is_vi,
                    "Đã xuất danh sách gõ tắt chuẩn UniKey thành công.",
                    "Exported macros in UniKey format.",
                )
                .to_string();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .set_file_name("minkey_snippets.txt")
                            .add_filter("UniKey Macro", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(exported.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi tệp: {e}"))?;
                        Ok(ok_msg)
                    },
                    Message::SnippetExportCompleted,
                )
            }
            Message::SnippetExportCompleted(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            _ => return None,
        };
        Some(task)
    }

    pub(super) fn clear_snippet_editor_state(&mut self) {
        self.snippet_editing_trigger = None;
        self.snippet_editing_enabled = true;
        self.snippet_trigger.clear();
        self.snippet_expansion_content = text_editor::Content::new();
        self.snippet_category.clear();
        self.snippet_case_sensitive = false;
    }
}
