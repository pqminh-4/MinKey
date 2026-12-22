use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use iced::futures::SinkExt;
use iced::widget::text_editor;
use minkey_ai::CancelToken;
use minkey_core::{Charset, TextCaseTransform, convert_text, detect_charset};
use minkey_platform_win::{
    PlatformEvent, open_url_unelevated, query_auto_start_status,
    query_windows_apps_use_light_theme, read_clipboard_text, request_relaunch_as_admin,
    set_auto_start_configured, write_clipboard_text,
};
use minstudio_ui::FloatingDockState;

use crate::config_store::{
    PersistedGlassSettings, PersistentStore, SingleProfileBundle, UserProfile,
    normalize_performance_mode, normalize_ui_accent, normalize_ui_theme,
    set_portable_local_config_mode, theme_mode_to_id,
};
use crate::diagnostics::{self, DiagnosticRuntimeContext};
use crate::i18n::{backdrop_status_label, charset_label, input_method_name, tr};
use crate::updater::{
    UpdateError, UpdateProgress, check_for_updates, download_and_verify_update,
    extract_short_summary, launch_staged_update,
};

use super::MinKeyApp;
use super::messages::{
    CaseOpt, CharsetOpt, Message, NavTab, SystemSubTab, ToastTone, editor_text_trimmed_end_nl,
};

impl MinKeyApp {
    pub(super) fn refresh_autostart_async() -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(query_auto_start_status)
                    .await
                    .unwrap_or_default()
            },
            Message::AutoStartStatusLoaded,
        )
    }

    pub(super) fn refresh_diagnostic_logs_async(max_lines: usize, is_vi: bool) -> Task<Message> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    diagnostics::read_recent_logs_localized(max_lines, is_vi)
                })
                .await
                .unwrap_or_default()
            },
            Message::DiagnosticLogsLoaded,
        )
    }

    fn apply_autostart_async(&mut self, enabled: bool, ok_msg: impl Into<String>) -> Task<Message> {
        self.autostart_busy = true;
        let elev = self.effective_auto_elevate();
        let min = self.store.start_minimized_to_tray;
        let ok_msg = ok_msg.into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || set_auto_start_configured(enabled, elev, min))
                    .await
                    .unwrap_or_else(|e| Err(format!("Auto-Start background task error: {e}")))
            },
            move |result| Message::AutoStartApplyFinished { ok_msg, result },
        )
    }

    pub(super) fn perform_quick_convert_clipboard(&mut self) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let clip = read_clipboard_text().unwrap_or_default();
        if clip.trim().is_empty() {
            return self.show_toast(
                ToastTone::Warn,
                tr(
                    is_vi,
                    "Clipboard đang trống — hãy sao chép văn bản trước.",
                    "Clipboard is empty — copy some text first.",
                ),
            );
        }
        let detected = detect_charset(&clip);
        let (src, dst) = if detected != Charset::Unicode {
            (detected, Charset::Unicode)
        } else {
            let dst = if self.conv_target == Charset::Unicode {
                Charset::VniWindows
            } else {
                self.conv_target
            };
            (Charset::Unicode, dst)
        };
        let converted = convert_text(&clip, src, dst, false, TextCaseTransform::Keep);
        if write_clipboard_text(&converted) {
            self.conv_source = src;
            self.conv_target = dst;
            self.conv_input_content = text_editor::Content::with_text(&clip);
            self.conv_output_content = text_editor::Content::with_text(&converted);
            let src_name = charset_label(src, is_vi);
            let dst_name = charset_label(dst, is_vi);
            self.conv_detected_hint = Some(if is_vi {
                format!("Tự nhận diện: {src_name} → {dst_name}")
            } else {
                format!("Auto-detected: {src_name} → {dst_name}")
            });
            self.show_toast(
                ToastTone::Ok,
                if is_vi {
                    format!("Đã chuyển mã nhanh Clipboard ({src_name} → {dst_name}).")
                } else {
                    format!("Quick-converted clipboard ({src_name} → {dst_name}).")
                },
            )
        } else {
            self.show_toast(
                ToastTone::Err,
                tr(
                    is_vi,
                    "Không thể ghi kết quả chuyển mã vào Clipboard.",
                    "Failed to write converted text to Clipboard.",
                ),
            )
        }
    }

    fn schedule_glass_debounced_save(&mut self) -> Task<Message> {
        self.glass_save_seq = self.glass_save_seq.wrapping_add(1);
        let seq = self.glass_save_seq;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(250)).await;
                seq
            },
            Message::GlassDebouncedSave,
        )
    }

    fn reset_transient_editors_on_profile_change(&mut self) {
        self.clear_snippet_editor_state();
        self.ai_api_key_input.clear();
        self.ai_test_feedback = None;
        self.profile_confirm_delete = None;
        self.renaming_profile_id = None;
        self.rename_profile_input.clear();
        self.recording_hotkey = None;
    }

    pub(super) fn handle_system_message(&mut self, message: Message) -> Option<Task<Message>> {
        let is_vi = self.ui_is_vi();
        let task = match message {
            /* ---------------- Theme, Language, Glass, Dock & Performance ---------------- */
            Message::BackdropUpdated(status) => {
                self.backdrop_status = status;
                Task::none()
            }
            Message::ToggleUiLanguage => {
                self.store.ui_lang_vi = !self.store.ui_lang_vi;
                let new_vi = self.store.ui_lang_vi;
                self.persist_store();
                Self::refresh_diagnostic_logs_async(40, new_vi)
            }
            Message::SetThemeMode(mode) => {
                self.store.ui_theme = theme_mode_to_id(mode).to_string();
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::CycleThemeMode => {
                let next = self.effective_theme_mode().next();
                self.update(Message::SetThemeMode(next))
            }
            Message::SetTheme(theme) => {
                self.store.ui_theme = normalize_ui_theme(&theme);
                self.windows_uses_light = query_windows_apps_use_light_theme();
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                self.apply_dwm_style_all()
            }
            Message::ToggleTheme => self.update(Message::CycleThemeMode),
            Message::SetAccent(acc) => {
                self.store.ui_accent = normalize_ui_accent(acc.as_str());
                self.refresh_backdrop();
                self.sync_hud_prefs();
                self.persist_store();
                Task::none()
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.store.dock_pinned = self.dock.pinned;
                self.persist_store();
                Task::none()
            }
            Message::ToggleGlassPanel => {
                self.command_palette_open = false;
                self.active_tab = NavTab::System;
                self.system_sub_tab = SystemSubTab::PerformanceTheme;
                self.sync_telemetry_flag();
                Task::none()
            }
            Message::SetGlassPreset(preset) => {
                self.glass = preset;
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.persist_store();
                self.apply_dashboard_backdrop()
            }
            Message::SetBackdropFrost(val) => {
                self.glass = self.glass.with_backdrop_frost(val);
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.schedule_glass_debounced_save()
            }
            Message::SetMenuExpandedFrost(val) => {
                self.glass = self.glass.with_menu_expanded_frost(val);
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.schedule_glass_debounced_save()
            }
            Message::SetBlurMode(blur_mode) => {
                self.glass.blur_mode = blur_mode;
                self.store.glass = PersistedGlassSettings::from_glass_settings(self.glass);
                self.persist_store();
                self.apply_dashboard_backdrop()
            }
            Message::GlassDebouncedSave(seq) => {
                if self.glass_save_seq == seq {
                    self.persist_store();
                }
                Task::none()
            }
            Message::SetPerformanceMode(mode) => {
                self.store.performance_mode = normalize_performance_mode(&mode);
                if !self.is_lite() {
                    diagnostics::clear_gpu_fallback_flag();
                }
                self.sync_hud_prefs();
                self.persist_store();
                let mut tasks = vec![self.apply_dashboard_backdrop()];
                if self.renderer_restart_needed() {
                    let msg = if self.is_lite() {
                        tr(
                            is_vi,
                            "Đã chọn Siêu nhẹ — khởi động lại nhanh trong Hệ thống để chuyển hẳn sang CPU (0 MB VRAM).",
                            "Ultra-Lite selected — restart in Settings to switch fully to CPU (0 MB VRAM).",
                        )
                    } else {
                        tr(
                            is_vi,
                            "Đã chọn Đẹp đầy đủ (GPU) — khởi động lại nhanh trong Hệ thống để bật tăng tốc GPU.",
                            "Full Quality GPU selected — restart in Settings to enable GPU acceleration.",
                        )
                    };
                    tasks.push(self.show_toast(ToastTone::Info, msg));
                }
                Task::batch(tasks)
            }
            Message::CyclePerformanceMode => {
                let next = match self.store.performance_mode.as_str() {
                    "auto" => "lite",
                    "lite" => "quality",
                    _ => "auto",
                };
                self.update(Message::SetPerformanceMode(next.to_string()))
            }
            Message::RelaunchForRenderer => {
                let Ok(exe) = std::env::current_exe() else {
                    return Some(self.show_toast(
                        ToastTone::Err,
                        tr(
                            is_vi,
                            "Không xác định được đường dẫn thực thi của MinKey.",
                            "Could not determine MinKey executable path.",
                        ),
                    ));
                };
                if !self.is_lite() {
                    diagnostics::clear_gpu_fallback_flag();
                } else {
                    diagnostics::mark_wgpu_boot_succeeded();
                }
                self.persist_store_sync();
                self.shutdown_platform_service();
                match std::process::Command::new(exe)
                    .env_remove("ICED_BACKEND")
                    .args(["--relaunch", "--no-elevate"])
                    .spawn()
                {
                    Ok(_) => iced::exit(),
                    Err(e) => {
                        diagnostics::log_line("ERROR", &format!("RelaunchForRenderer failed: {e}"));
                        self.ensure_platform_service_running();
                        self.show_toast(
                            ToastTone::Err,
                            if is_vi {
                                format!("Không thể khởi động lại MinKey: {e}")
                            } else {
                                format!("Failed to restart MinKey: {e}")
                            },
                        )
                    }
                }
            }

            /* ---------------- Charset Converter ---------------- */
            Message::ConvSourceChanged(CharsetOpt { value: cs, .. }) => {
                self.conv_source = cs;
                self.conv_detected_hint = None;
                Task::none()
            }
            Message::ConvTargetChanged(CharsetOpt { value: cs, .. }) => {
                self.conv_target = cs;
                Task::none()
            }
            Message::ConvSwapCharsets => {
                std::mem::swap(&mut self.conv_source, &mut self.conv_target);
                Task::none()
            }
            Message::ConvCaseChanged(CaseOpt { value: c, .. }) => {
                self.conv_case = c;
                Task::none()
            }
            Message::ConvStripChanged(v) => {
                self.conv_strip_diacritics = v;
                Task::none()
            }
            Message::ConvInputAction(action) => {
                self.conv_input_content.perform(action);
                Task::none()
            }
            Message::ConvOutputAction(action) => {
                // Keep output editor selectable & copyable, but strictly read-only!
                if !action.is_edit() {
                    self.conv_output_content.perform(action);
                }
                Task::none()
            }
            Message::ConvAutoDetect => {
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                if raw.trim().is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy dán văn bản vào ô gốc trước khi nhận diện bảng mã.",
                            "Paste source text before auto-detecting charset.",
                        ),
                    ));
                }
                let detected = detect_charset(&raw);
                self.conv_source = detected;
                if detected != Charset::Unicode {
                    self.conv_target = Charset::Unicode;
                }
                let label = charset_label(detected, is_vi);
                let hint = if is_vi {
                    format!("Đã nhận diện bảng mã nguồn: {label}")
                } else {
                    format!("Detected source charset: {label}")
                };
                self.conv_detected_hint = Some(hint.clone());
                self.show_toast(ToastTone::Ok, hint)
            }
            Message::ConvRun => {
                let raw = editor_text_trimmed_end_nl(&self.conv_input_content);
                let out = convert_text(
                    &raw,
                    self.conv_source,
                    self.conv_target,
                    self.conv_strip_diacritics,
                    self.conv_case,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                Task::none()
            }
            Message::ConvPasteAndRun => {
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(is_vi, "Clipboard đang trống.", "Clipboard is empty."),
                    ));
                }
                let detected = detect_charset(&clip);
                if detected != Charset::Unicode {
                    self.conv_source = detected;
                    self.conv_target = Charset::Unicode;
                    let label = charset_label(detected, is_vi);
                    self.conv_detected_hint = Some(if is_vi {
                        format!("Tự nhận diện: {label}")
                    } else {
                        format!("Auto-detected: {label}")
                    });
                }
                self.conv_input_content = text_editor::Content::with_text(&clip);
                let out = convert_text(
                    &clip,
                    self.conv_source,
                    self.conv_target,
                    self.conv_strip_diacritics,
                    self.conv_case,
                );
                self.conv_output_content = text_editor::Content::with_text(&out);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return Some(self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã tự nhận diện, chuyển mã Clipboard và sao chép lại kết quả.",
                            "Auto-detected, converted Clipboard, and copied the result back.",
                        ),
                    ));
                }
                Task::none()
            }
            Message::QuickConvertClipboardNow => self.perform_quick_convert_clipboard(),
            Message::ConvCopyOutput => {
                let out = editor_text_trimmed_end_nl(&self.conv_output_content);
                if !out.is_empty() {
                    let _ = write_clipboard_text(&out);
                    return Some(self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã sao chép kết quả chuyển mã.",
                            "Copied converted text to Clipboard.",
                        ),
                    ));
                }
                Task::none()
            }
            Message::ConvClear => {
                self.conv_input_content = text_editor::Content::new();
                self.conv_output_content = text_editor::Content::new();
                self.conv_detected_hint = None;
                Task::none()
            }

            /* ---------------- Profiles (Switch / Create / Rename / Merge / Backup) ---------------- */
            Message::SwitchProfile(id) => {
                if self.store.profiles.iter().any(|p| p.id == id) {
                    self.store.active_profile_id = id;
                    self.reset_transient_editors_on_profile_change();
                    let prof = self.store.active_profile().clone();
                    self.runtime_vietnamese_enabled = prof.engine.vietnamese_enabled;
                    self.shared.update_engine_config(prof.engine);
                    self.shared.update_platform_settings(prof.platform);
                    self.shared.set_snippets(prof.snippets);
                    self.shared.set_ai_hotkey_enabled(prof.ai.enabled);
                    let has_key = self.provider_has_api_key(&prof.ai.provider);
                    self.store.active_profile_mut().ai.has_api_key = has_key;
                    self.sync_tray_profiles();
                    self.persist_store();
                    let toast = self.show_toast(
                        ToastTone::Ok,
                        if is_vi {
                            format!("Đã chuyển sang hồ sơ \"{}\".", prof.name)
                        } else {
                            format!("Switched to profile \"{}\".", prof.name)
                        },
                    );
                    return Some(Task::batch([toast, Self::refresh_vault_key_states_async()]));
                }
                Task::none()
            }
            Message::NewProfileNameChanged(n) => {
                self.new_profile_name = n;
                Task::none()
            }
            Message::CreateProfile => {
                let name = self.new_profile_name.trim().to_string();
                if name.is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập tên hồ sơ mới.",
                            "Enter a name for the new profile.",
                        ),
                    ));
                }
                let id = format!("profile_{}", chrono::Local::now().timestamp_millis());
                let mut cloned = self.store.active_profile().clone();
                cloned.id = id.clone();
                cloned.name = name.clone();
                self.store.profiles.push(cloned);
                self.store.active_profile_id = id;
                self.new_profile_name.clear();
                self.reset_transient_editors_on_profile_change();
                self.sync_tray_profiles();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã tạo hồ sơ \"{name}\".")
                    } else {
                        format!("Created profile \"{name}\".")
                    },
                )
            }
            Message::StartRenameProfile(id) => {
                if let Some(p) = self.store.profiles.iter().find(|p| p.id == id) {
                    self.renaming_profile_id = Some(id);
                    self.rename_profile_input = p.name.clone();
                    self.profile_confirm_delete = None;
                }
                Task::none()
            }
            Message::RenameProfileInputChanged(s) => {
                self.rename_profile_input = s;
                Task::none()
            }
            Message::CancelRenameProfile => {
                self.renaming_profile_id = None;
                self.rename_profile_input.clear();
                Task::none()
            }
            Message::CommitRenameProfile => {
                let Some(id) = self.renaming_profile_id.clone() else {
                    return Some(Task::none());
                };
                match self.store.rename_profile(&id, &self.rename_profile_input) {
                    Ok(name) => {
                        self.renaming_profile_id = None;
                        self.rename_profile_input.clear();
                        self.sync_tray_profiles();
                        self.persist_store();
                        self.show_toast(
                            ToastTone::Ok,
                            if is_vi {
                                format!("Đã đổi tên hồ sơ thành \"{name}\".")
                            } else {
                                format!("Renamed profile to \"{name}\".")
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Warn, e),
                }
            }
            Message::RequestDeleteProfile(id) => {
                self.profile_confirm_delete = Some(id);
                self.renaming_profile_id = None;
                Task::none()
            }
            Message::CancelDeleteProfile => {
                self.profile_confirm_delete = None;
                Task::none()
            }
            Message::DeleteProfile(id) => {
                self.profile_confirm_delete = None;
                if self.store.profiles.len() <= 1 {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Phải giữ lại ít nhất 1 hồ sơ.",
                            "At least one profile must be kept.",
                        ),
                    ));
                }
                self.store.profiles.retain(|p| p.id != id);
                if self.store.active_profile_id == id {
                    let first_id = self.store.profiles[0].id.clone();
                    return Some(self.update(Message::SwitchProfile(first_id)));
                }
                self.sync_tray_profiles();
                self.persist_store();
                self.show_toast(
                    ToastTone::Info,
                    tr(is_vi, "Đã xoá hồ sơ thành công.", "Profile deleted."),
                )
            }
            Message::ExportProfileRequested => {
                self.sync_remembered_modes_to_store();
                let json = serde_json::to_string_pretty(&self.store).unwrap_or_default();
                let title = tr(
                    is_vi,
                    "Xuất bản sao lưu toàn bộ cấu hình MinKey",
                    "Export Full MinKey Backup",
                );
                let ok_msg = tr(
                    is_vi,
                    "Đã xuất tệp sao lưu toàn bộ MinKey thành công.",
                    "Exported full MinKey backup successfully.",
                )
                .to_string();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .set_file_name("minkey_backup.minkey.json")
                            .add_filter("MinKey Backup", &["json"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(json.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi tệp sao lưu: {e}"))?;
                        Ok(ok_msg)
                    },
                    Message::ExportProfileFinished,
                )
            }
            Message::ExportActiveProfileRequested => {
                let active_id = self.store.active_profile_id.clone();
                let Ok(json) = self.store.export_single_profile(&active_id) else {
                    return Some(Task::none());
                };
                let safe_name: String = self
                    .active_profile()
                    .id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let file_name = format!(
                    "minkey_profile_{}.minkey-profile.json",
                    if safe_name.is_empty() {
                        "active"
                    } else {
                        &safe_name
                    }
                );
                let title = tr(
                    is_vi,
                    "Xuất riêng hồ sơ đang dùng (.minkey-profile.json)",
                    "Export Active Profile Only (.minkey-profile.json)",
                );
                let ok_msg = tr(
                    is_vi,
                    "Đã xuất riêng hồ sơ đang dùng thành công.",
                    "Exported active profile successfully.",
                )
                .to_string();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .set_file_name(&file_name)
                            .add_filter("MinKey Profile", &["json"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(json.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi tệp hồ sơ: {e}"))?;
                        Ok(ok_msg)
                    },
                    Message::ExportProfileFinished,
                )
            }
            Message::ExportProfileFinished(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::ImportProfileRequested => {
                let title = tr(
                    is_vi,
                    "Nhập bản sao lưu toàn bộ MinKey (.minkey.json)",
                    "Import Full MinKey Backup (.minkey.json)",
                );
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter("MinKey Backup", &["json"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let bytes = file.read().await;
                        if bytes.len() > 5 * 1024 * 1024 {
                            return Err("Tệp sao lưu vượt quá 5 MB.".to_string());
                        }
                        String::from_utf8(bytes)
                            .map_err(|_| "Tệp sao lưu không phải UTF-8 hợp lệ.".to_string())
                    },
                    Message::ImportProfileLoaded,
                )
            }
            Message::ImportProfileLoaded(res) => match res {
                Ok(raw) => match serde_json::from_str::<PersistentStore>(&raw) {
                    Ok(mut parsed) if !parsed.profiles.is_empty() => {
                        parsed.sanitize_and_deduplicate();
                        self.store = parsed;
                        self.reset_transient_editors_on_profile_change();
                        self.glass = self.store.glass.to_glass_settings();
                        self.dock = if self.store.dock_pinned {
                            FloatingDockState::pinned_expanded()
                        } else {
                            FloatingDockState::compact_minimal()
                        };
                        let active = self.store.active_profile().clone();
                        self.runtime_vietnamese_enabled = active.engine.vietnamese_enabled;
                        self.shared.update_engine_config(active.engine);
                        self.shared.update_platform_settings(active.platform);
                        self.shared.set_snippets(active.snippets);
                        self.shared.set_ai_hotkey_enabled(active.ai.enabled);
                        self.shared
                            .load_remembered_app_modes(self.store.remembered_app_modes.clone());
                        self.sync_tray_profiles();
                        self.refresh_backdrop();
                        self.sync_hud_prefs();
                        self.persist_store();
                        let toast_task = self.show_toast(
                            ToastTone::Ok,
                            tr(
                                is_vi,
                                "Đã khôi phục toàn bộ cấu hình MinKey thành công.",
                                "Restored full MinKey backup successfully.",
                            ),
                        );
                        Task::batch([
                            toast_task,
                            self.apply_dwm_style_all(),
                            Self::refresh_vault_key_states_async(),
                        ])
                    }
                    _ => self.show_toast(
                        ToastTone::Err,
                        tr(
                            is_vi,
                            "Tệp JSON không đúng định dạng sao lưu MinKey.",
                            "JSON file is not a valid MinKey backup.",
                        ),
                    ),
                },
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::ImportSingleProfileRequested => {
                let title = tr(
                    is_vi,
                    "Nhập gộp 1 hồ sơ (.minkey-profile.json)",
                    "Merge Single Profile (.minkey-profile.json)",
                );
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter("MinKey Profile", &["json"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let bytes = file.read().await;
                        if bytes.len() > 2 * 1024 * 1024 {
                            return Err("Tệp hồ sơ vượt quá 2 MB.".to_string());
                        }
                        String::from_utf8(bytes)
                            .map_err(|_| "Tệp hồ sơ không phải UTF-8 hợp lệ.".to_string())
                    },
                    Message::ImportSingleProfileLoaded,
                )
            }
            Message::ImportSingleProfileLoaded(res) => match res {
                Ok(raw) => {
                    let parsed_profile = serde_json::from_str::<SingleProfileBundle>(&raw)
                        .map(|b| b.profile)
                        .or_else(|_| serde_json::from_str::<UserProfile>(&raw));
                    match parsed_profile {
                        Ok(prof) => {
                            let new_id = self.store.merge_imported_profile(prof);
                            let name = self
                                .store
                                .profiles
                                .iter()
                                .find(|p| p.id == new_id)
                                .map(|p| p.name.clone())
                                .unwrap_or_default();
                            self.sync_tray_profiles();
                            self.persist_store();
                            let switch_task = self.update(Message::SwitchProfile(new_id));
                            let toast_task = self.show_toast(
                                ToastTone::Ok,
                                if is_vi {
                                    format!(
                                        "Đã nhập gộp hồ sơ \"{name}\" (giữ nguyên cài đặt chung & các hồ sơ khác)."
                                    )
                                } else {
                                    format!(
                                        "Merged profile \"{name}\" without overwriting global settings or existing profiles."
                                    )
                                },
                            );
                            Task::batch([switch_task, toast_task])
                        }
                        Err(_) => self.show_toast(
                            ToastTone::Err,
                            tr(
                                is_vi,
                                "Tệp JSON không phải hồ sơ đơn MinKey hợp lệ.",
                                "JSON file is not a valid single MinKey profile.",
                            ),
                        ),
                    }
                }
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },

            /* ---------------- Windows, Portable Config, Diagnostics & Updates ---------------- */
            Message::AutoStartStatusLoaded(status) => {
                self.autostart = status;
                self.autostart_busy = false;
                Task::none()
            }
            Message::AutoStartApplyFinished { ok_msg, result } => {
                self.autostart_busy = false;
                match result {
                    Ok(status) => {
                        self.autostart = status;
                        if !ok_msg.is_empty() {
                            return Some(self.show_toast(ToastTone::Ok, ok_msg));
                        }
                        Task::none()
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::ToggleAutoStart(enabled) => {
                let msg = if enabled {
                    tr(
                        is_vi,
                        "Đã bật tự khởi động cùng Windows.",
                        "Enabled launch at Windows startup.",
                    )
                } else {
                    tr(
                        is_vi,
                        "Đã tắt tự khởi động cùng Windows.",
                        "Disabled launch at Windows startup.",
                    )
                };
                self.apply_autostart_async(enabled, msg)
            }
            Message::SetStartMinimized(v) => {
                self.store.start_minimized_to_tray = v;
                self.persist_store();
                if self.autostart.enabled {
                    return Some(self.apply_autostart_async(true, ""));
                }
                Task::none()
            }
            Message::SetAutoElevate(v) => {
                self.store.auto_elevate_admin = v;
                self.persist_store();
                if v && !self.can_use_elevated_auto_start {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Chỉ hỗ trợ nâng quyền tự động khi cài đặt trong Program Files (bản Portable chạy quyền Standard để bảo mật).",
                            "Auto-elevation is only supported when installed in Program Files (Portable runs as Standard User for security).",
                        ),
                    ));
                }
                if self.autostart.enabled {
                    return Some(self.apply_autostart_async(
                        true,
                        tr(
                            is_vi,
                            "Đã cập nhật quyền tác vụ khởi động Windows.",
                            "Updated Windows startup task privileges.",
                        ),
                    ));
                }
                Task::none()
            }
            Message::SyncAutoStartNow => self.apply_autostart_async(
                true,
                tr(
                    is_vi,
                    "Đã đồng bộ tác vụ khởi động Windows.",
                    "Synchronized Windows startup task.",
                ),
            ),
            Message::RelaunchAsAdmin => {
                self.persist_store_sync();
                self.shutdown_platform_service();
                match request_relaunch_as_admin() {
                    Ok(()) => iced::exit(),
                    Err(e) => {
                        self.ensure_platform_service_running();
                        self.show_toast(ToastTone::Warn, e)
                    }
                }
            }
            Message::TogglePortableLocalConfig(enable) => {
                self.sync_remembered_modes_to_store();
                match set_portable_local_config_mode(enable, &self.store) {
                    Ok(path) => {
                        self.portable_local_config = enable;
                        self.show_toast(
                            ToastTone::Ok,
                            if enable {
                                if is_vi {
                                    format!(
                                        "Đã bật lưu cấu hình Portable cạnh .exe ({})",
                                        path.display()
                                    )
                                } else {
                                    format!(
                                        "Enabled Portable local config beside .exe ({})",
                                        path.display()
                                    )
                                }
                            } else if is_vi {
                                format!(
                                    "Đã chuyển lại lưu cấu hình trong AppData ({})",
                                    path.display()
                                )
                            } else {
                                format!(
                                    "Switched back to AppData config storage ({})",
                                    path.display()
                                )
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Err, e),
                }
            }
            Message::RefreshDiagnosticLogs => {
                let toast = self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã làm mới nhật ký chẩn đoán.",
                        "Diagnostic logs refreshed.",
                    ),
                );
                Task::batch([toast, Self::refresh_diagnostic_logs_async(60, is_vi)])
            }
            Message::DiagnosticLogsLoaded(text) => {
                self.diagnostics_log_text = text;
                Task::none()
            }
            Message::ClearDiagnosticLogs => {
                let toast = self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã xoá tệp nhật ký chẩn đoán.",
                        "Diagnostic log files cleared.",
                    ),
                );
                let clear_task = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            diagnostics::clear_logs();
                            diagnostics::read_recent_logs_localized(60, is_vi)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::DiagnosticLogsLoaded,
                );
                Task::batch([toast, clear_task])
            }
            Message::ExportDiagnosticReport => {
                let eng = self.engine();
                let plat = self.platform();
                let theme_id = theme_mode_to_id(self.effective_theme_mode());
                let bd_label = backdrop_status_label(self.backdrop_status, false);
                let method_label = input_method_name(eng.input_method, false);
                let cs_label = charset_label(eng.charset, false);
                let inj_label = format!("{:?}", plat.injection_mode);
                let mut report = diagnostics::build_diagnostic_report(&DiagnosticRuntimeContext {
                    hw: &self.hw_profile,
                    is_admin: self.is_admin,
                    is_portable: self.is_portable,
                    portable_local_cfg: self.portable_local_config,
                    launch_renderer_is_lite: self.launch_renderer_is_lite,
                    gpu_fallback_active: self.gpu_fallback_active,
                    theme_mode: theme_id,
                    backdrop_status: bd_label,
                    input_method: method_label,
                    charset: cs_label,
                    injection_mode: &inj_label,
                    autostart: &self.autostart,
                    hook_reinstalls: self.shared.hook_reinstall_count(),
                    stuck_mod_recoveries: self.shared.stuck_mod_recoveries(),
                    last_latency_us: self.last_latency_us,
                });
                report.push_str(&format!(
                    "\n=== Typing Stats ===\nVietnamese words: {}\nEnglish restores: {}\nSnippet expansions: {}\nCharacters saved: {}\n",
                    self.store.typing_stats.vietnamese_words,
                    self.store.typing_stats.english_restores,
                    self.store.typing_stats.snippet_expansions,
                    self.store.typing_stats.chars_saved,
                ));
                let title = tr(
                    is_vi,
                    "Xuất báo cáo chẩn đoán MinKey",
                    "Export MinKey Diagnostic Report",
                );
                let ok_msg = tr(
                    is_vi,
                    "Đã xuất báo cáo chẩn đoán MinKey thành công.",
                    "Exported diagnostic report successfully.",
                )
                .to_string();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .set_file_name("minkey_diagnostic_report.txt")
                            .add_filter("Text Report", &["txt"])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(report.as_bytes())
                            .await
                            .map_err(|e| format!("Lỗi ghi báo cáo chẩn đoán: {e}"))?;
                        Ok(ok_msg)
                    },
                    Message::DiagnosticReportExported,
                )
            }
            Message::DiagnosticReportExported(res) => match res {
                Ok(msg) => self.show_toast(ToastTone::Ok, msg),
                Err(e) if !e.is_empty() => self.show_toast(ToastTone::Err, e),
                Err(_) => Task::none(),
            },
            Message::SetAutoCheckUpdates(v) => {
                self.store.auto_check_updates = v;
                self.persist_store();
                Task::none()
            }
            Message::CheckUpdatesNow(manual) => {
                if self.checking_update {
                    return Some(Task::none());
                }
                self.checking_update = true;
                if manual {
                    self.update_status_msg = Some(
                        tr(
                            is_vi,
                            "Đang kiểm tra GitHub Releases...",
                            "Checking GitHub Releases...",
                        )
                        .to_string(),
                    );
                }
                let skipped = self.store.skipped_update_version.clone();
                Task::perform(
                    async move { check_for_updates(skipped, manual).await },
                    move |result| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.checking_update = false;
                match result {
                    Ok(Some(info)) => {
                        let summary = extract_short_summary(&info.release_notes);
                        self.shared
                            .emit(PlatformEvent::UpdateAvailableNotification {
                                version: info.latest_version.clone(),
                                summary,
                                silent: manual,
                            });
                        self.available_update = Some(info.clone());
                        self.update_status_msg = Some(if is_vi {
                            format!("Có bản cập nhật mới v{}!", info.latest_version)
                        } else {
                            format!("New update available: v{}!", info.latest_version)
                        });
                        if manual {
                            self.update_modal_open = true;
                        }
                        Task::none()
                    }
                    Ok(None) => {
                        if manual {
                            self.update_status_msg = Some(if is_vi {
                                format!(
                                    "Bạn đang dùng phiên bản mới nhất (v{}).",
                                    env!("CARGO_PKG_VERSION")
                                )
                            } else {
                                format!(
                                    "You are running the latest version (v{}).",
                                    env!("CARGO_PKG_VERSION")
                                )
                            });
                            return Some(self.show_toast(
                                ToastTone::Ok,
                                tr(
                                    is_vi,
                                    "MinKey đã là phiên bản mới nhất.",
                                    "MinKey is already up to date.",
                                ),
                            ));
                        }
                        Task::none()
                    }
                    Err(e) => {
                        diagnostics::log_line("WARN", &format!("Update check failed: {e}"));
                        if manual {
                            self.update_status_msg = Some(e.clone());
                            return Some(self.show_toast(ToastTone::Err, e));
                        }
                        Task::none()
                    }
                }
            }
            Message::SkipUpdateVersion => {
                if let Some(info) = self.available_update.take() {
                    self.store.skipped_update_version = Some(info.latest_version);
                    self.persist_store();
                    self.shared.emit(PlatformEvent::UpdateNotificationCleared);
                }
                self.update_modal_open = false;
                Task::none()
            }
            Message::StartUpdateInstall => {
                let Some(info) = self.available_update.clone() else {
                    return Some(Task::none());
                };
                if self.update_installing {
                    return Some(Task::none());
                }
                // Flush unsaved settings & typing stats BEFORE Portable swap / installer relaunch!
                self.persist_store_sync();

                let cancel_token = CancelToken::new();
                self.update_cancel = Some(cancel_token.clone());
                self.update_installing = true;
                self.update_error = None;
                self.update_progress = Some(UpdateProgress {
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: 0.0,
                    message: Some(
                        tr(
                            is_vi,
                            "Đang chuẩn bị tải gói cập nhật...",
                            "Preparing update package download...",
                        )
                        .to_string(),
                    ),
                });
                let service_arc = Arc::clone(&self.service);
                let mutex_arc = Arc::clone(&self.single_instance);
                Task::run(
                    iced::stream::channel(64, async move |mut sender| {
                        let mut progress_sender = sender.clone();
                        let res = download_and_verify_update(&info, Some(&cancel_token), |prog| {
                            let _ = progress_sender.try_send(Message::UpdateDownloadProgress(prog));
                        })
                        .await;
                        match res {
                            Ok(staged) => {
                                let _ = sender
                                    .send(Message::UpdateDownloadProgress(UpdateProgress {
                                        downloaded_bytes: 0,
                                        total_bytes: None,
                                        percent: 100.0,
                                        message: Some(
                                            tr(
                                                is_vi,
                                                "Chữ ký Ed25519 hợp lệ! Đang khởi chạy cập nhật...",
                                                "Ed25519 signature verified! Launching updater...",
                                            )
                                            .to_string(),
                                        ),
                                    }))
                                    .await;
                                // Run blocking service shutdown + elevated ShellExecuteExW off the tokio worker!
                                let launch_res = tokio::task::spawn_blocking(move || {
                                    if let Ok(mut guard) = service_arc.lock()
                                        && let Some(mut svc) = guard.take()
                                    {
                                        svc.shutdown();
                                    }
                                    if let Ok(mut guard) = mutex_arc.lock() {
                                        let _ = guard.take();
                                    }
                                    launch_staged_update(staged)
                                })
                                .await
                                .unwrap_or_else(|e| Err(format!("Update launch task error: {e}")));

                                match launch_res {
                                    Ok(()) => {
                                        let _ = sender.send(Message::QuitApp).await;
                                    }
                                    Err(e) => {
                                        let _ = sender.send(Message::UpdateInstallFailed(e)).await;
                                    }
                                }
                            }
                            Err(UpdateError::Cancelled) => {
                                let _ = sender.send(Message::UpdateInstallCancelled).await;
                            }
                            Err(UpdateError::Message(e)) => {
                                let _ = sender.send(Message::UpdateInstallFailed(e)).await;
                            }
                        }
                    }),
                    |m| m,
                )
            }
            Message::CancelUpdateDownload => {
                if let Some(tok) = self.update_cancel.take() {
                    tok.cancel();
                }
                Task::none()
            }
            Message::UpdateDownloadProgress(prog) => {
                if self.update_installing {
                    self.update_progress = Some(prog);
                }
                Task::none()
            }
            Message::UpdateInstallCancelled => {
                self.update_installing = false;
                self.update_cancel = None;
                self.update_progress = None;
                self.update_error = None;
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã huỷ tải bản cập nhật.",
                        "Update download cancelled.",
                    ),
                )
            }
            Message::UpdateInstallFailed(e) => {
                self.update_installing = false;
                self.update_cancel = None;
                self.update_error = Some(e.clone());
                diagnostics::log_line("ERROR", &format!("Update install failed: {e}"));
                self.ensure_platform_service_running();
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                if let Err(e) = open_url_unelevated(&url) {
                    return Some(self.show_toast(ToastTone::Err, e));
                }
                Task::none()
            }
            _ => return None,
        };
        Some(task)
    }
}
