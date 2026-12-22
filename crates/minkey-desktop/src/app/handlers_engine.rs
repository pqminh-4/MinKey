use std::collections::HashSet;

use iced::Task;
use iced::keyboard;
use iced::widget::image as iced_image;
use minkey_core::{CustomKeymap, EngineConfig};
use minkey_platform_win::{
    AppInputRule, CustomHotkey, PlatformEvent, get_app_icon_png_bytes, recheck_foreground_app,
};

use crate::config_store::TypingStats;
use crate::i18n::{format_hotkey_conflicts, tr};

use super::MinKeyApp;
use super::messages::{
    AppRuleOpt, CharsetOpt, CustomKeyField, HotkeyRecordTarget, MAX_APP_ICON_CACHE, Message,
    OptionalCharsetOpt, OptionalMethodOpt, OptionalSnippetsOpt, ToastTone, breakdown_utf8_word,
    build_recorded_hotkey, iced_key_to_win_vk, normalize_exe_input, pick_changed_ascii_char,
    prune_empty_override,
};

impl MinKeyApp {
    /// Captures a keyboard event while the interactive Hotkey Recorder is active.
    pub(super) fn handle_hotkey_record_key(
        &mut self,
        target: HotkeyRecordTarget,
        key: &keyboard::Key,
        physical: &keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
            self.recording_hotkey = None;
            return self.show_toast(
                ToastTone::Info,
                tr(is_vi, "Đã huỷ ghi phím tắt.", "Hotkey recording cancelled."),
            );
        }
        // Ignore pure modifier presses until the main key arrives
        let Some(vk) = iced_key_to_win_vk(key, physical) else {
            return Task::none();
        };
        let Some(hk) = build_recorded_hotkey(modifiers, vk) else {
            return self.show_toast(
                ToastTone::Warn,
                tr(
                    is_vi,
                    "Phím tắt toàn cục cần ít nhất 1 phím bổ trợ (Ctrl/Alt/Shift/Win) hoặc phím F1–F12.",
                    "Global hotkeys require at least one modifier (Ctrl/Alt/Shift/Win) or F1–F12.",
                ),
            );
        };
        self.recording_hotkey = None;
        let label = hk.display_label();
        let plat = &mut self.store.active_profile_mut().platform;
        match target {
            HotkeyRecordTarget::ViToggle => plat.vi_toggle_custom_hotkey = Some(hk),
            HotkeyRecordTarget::AiBar => plat.ai_hotkey = hk,
            HotkeyRecordTarget::QuickConvert => plat.quick_convert_hotkey = hk,
        }
        let conflicts = plat.find_hotkey_conflicts();
        self.sync_platform_and_save();
        if !conflicts.is_empty() {
            let conflict_str = format_hotkey_conflicts(&conflicts, is_vi);
            return self.show_toast(
                ToastTone::Warn,
                if is_vi {
                    format!("Đã lưu phím tắt {label} (cảnh báo trùng: {conflict_str}).")
                } else {
                    format!("Saved hotkey {label} (conflict warning: {conflict_str}).")
                },
            );
        }
        self.show_toast(
            ToastTone::Ok,
            if is_vi {
                format!("Đã đặt phím tắt mới: {label}")
            } else {
                format!("Updated hotkey to: {label}")
            },
        )
    }

    pub(super) fn handle_engine_message(&mut self, message: Message) -> Option<Task<Message>> {
        let is_vi = self.ui_is_vi();
        let task = match message {
            Message::ToggleVietnamese => {
                let next = !self.runtime_vietnamese_enabled;
                self.runtime_vietnamese_enabled = next;
                self.store.active_profile_mut().engine.vietnamese_enabled = next;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetInputMethod(method) => {
                self.store.active_profile_mut().engine.input_method = method;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetCharset(CharsetOpt { value: cs, .. }) => {
                self.store.active_profile_mut().engine.charset = cs;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetToneStyle(style) => {
                self.store.active_profile_mut().engine.tone_style = style;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetFreeToneMarking(v) => {
                self.store.active_profile_mut().engine.free_tone_marking = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSpellcheck(v) => {
                self.store.active_profile_mut().engine.spellcheck_enabled = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSmartEnglish(v) => {
                self.store.active_profile_mut().engine.smart_english_restore = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetAllowForeignConsonants(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .allow_foreign_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetQuickStartConsonants(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .quick_start_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetQuickEndConsonants(v) => {
                self.store.active_profile_mut().engine.quick_end_consonants = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetTelexBracketVowels(v) => {
                self.store.active_profile_mut().engine.telex_bracket_vowels = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetAutoCapitalize(v) => {
                self.store.active_profile_mut().engine.auto_capitalize = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSnippetsEnabled(v) => {
                self.store.active_profile_mut().engine.snippets_enabled = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSnippetsInEnglish(v) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .snippets_in_english_mode = v;
                self.sync_engine_and_save();
                Task::none()
            }
            Message::SetSnippetMultilineShiftEnter(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .snippet_multiline_shift_enter = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::UpdateCustomKey(field, raw) => {
                let km = &mut self.store.active_profile_mut().engine.custom_keymap;
                let current_char = match field {
                    CustomKeyField::ToneSac => km.tone_sac,
                    CustomKeyField::ToneHuyen => km.tone_huyen,
                    CustomKeyField::ToneHoi => km.tone_hoi,
                    CustomKeyField::ToneNga => km.tone_nga,
                    CustomKeyField::ToneNang => km.tone_nang,
                    CustomKeyField::RemoveTone => km.remove_tone,
                    CustomKeyField::CircumflexA => km.circumflex_a,
                    CustomKeyField::CircumflexE => km.circumflex_e,
                    CustomKeyField::CircumflexO => km.circumflex_o,
                    CustomKeyField::BreveA => km.breve_a,
                    CustomKeyField::HornOu => km.horn_ou,
                    CustomKeyField::StrokeD => km.stroke_d,
                };
                if let Some(ch) = pick_changed_ascii_char(&raw, current_char) {
                    let c = ch.to_ascii_lowercase();
                    match field {
                        CustomKeyField::ToneSac => km.tone_sac = c,
                        CustomKeyField::ToneHuyen => km.tone_huyen = c,
                        CustomKeyField::ToneHoi => km.tone_hoi = c,
                        CustomKeyField::ToneNga => km.tone_nga = c,
                        CustomKeyField::ToneNang => km.tone_nang = c,
                        CustomKeyField::RemoveTone => km.remove_tone = c,
                        CustomKeyField::CircumflexA => km.circumflex_a = c,
                        CustomKeyField::CircumflexE => km.circumflex_e = c,
                        CustomKeyField::CircumflexO => km.circumflex_o = c,
                        CustomKeyField::BreveA => km.breve_a = c,
                        CustomKeyField::HornOu => km.horn_ou = c,
                        CustomKeyField::StrokeD => km.stroke_d = c,
                    }
                    self.sync_engine_and_save();
                }
                Task::none()
            }
            Message::ResetCustomKeymap => {
                self.store.active_profile_mut().engine.custom_keymap = CustomKeymap::default();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục bảng phím tuỳ chỉnh mặc định.",
                        "Custom keymap restored to defaults.",
                    ),
                )
            }
            Message::ResetEngineDefaults => {
                let keep_vi = self.runtime_vietnamese_enabled;
                self.store.active_profile_mut().engine = EngineConfig {
                    vietnamese_enabled: keep_vi,
                    ..Default::default()
                };
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã khôi phục toàn bộ cài đặt bộ gõ về mặc định.",
                        "Engine settings restored to defaults.",
                    ),
                )
            }
            Message::UserEnWordInputChanged(s) => {
                self.user_en_word_input = s;
                Task::none()
            }
            Message::AddUserEnWord => {
                let word = self.user_en_word_input.trim().to_ascii_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập 1 từ tiếng Anh/thuật ngữ không có khoảng trắng (vd: kubectl).",
                            "Enter a single English/technical word without spaces (e.g. kubectl).",
                        ),
                    ));
                }
                let list = &mut self
                    .store
                    .active_profile_mut()
                    .engine
                    .user_english_whitelist;
                if !list.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_en_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã thêm \"{word}\" vào từ điển Tiếng Anh giữ nguyên.")
                    } else {
                        format!("Added \"{word}\" to English preserve whitelist.")
                    },
                )
            }
            Message::RemoveUserEnWord(word) => {
                self.store
                    .active_profile_mut()
                    .engine
                    .user_english_whitelist
                    .retain(|w| !w.eq_ignore_ascii_case(&word));
                self.sync_engine_and_save();
                Task::none()
            }
            Message::UserVnWordInputChanged(s) => {
                self.user_vn_word_input = s;
                Task::none()
            }
            Message::AddUserVnWord => {
                let word = self.user_vn_word_input.trim().to_lowercase();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập 1 từ tiếng Việt không có khoảng trắng (vd: bùng, xoã).",
                            "Enter a single Vietnamese word without spaces (e.g. xoã, quẩy).",
                        ),
                    ));
                }
                let list = &mut self.store.active_profile_mut().engine.user_vietnamese_words;
                // Unicode-aware case folding for Vietnamese diacritics (`Xoã` == `xoã`)
                if !list.iter().any(|w| w.to_lowercase() == word) {
                    list.push(word.clone());
                    list.sort();
                }
                self.user_vn_word_input.clear();
                self.sync_engine_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã thêm \"{word}\" vào từ điển Tiếng Việt ngoại lệ.")
                    } else {
                        format!("Added \"{word}\" to Vietnamese custom dictionary.")
                    },
                )
            }
            Message::RemoveUserVnWord(word) => {
                let target = word.to_lowercase();
                self.store
                    .active_profile_mut()
                    .engine
                    .user_vietnamese_words
                    .retain(|w| w.to_lowercase() != target);
                self.sync_engine_and_save();
                Task::none()
            }

            /* ---------------- Platform & Hotkey Recorder ---------------- */
            Message::SetInjectionMode(mode) => {
                self.store.active_profile_mut().platform.injection_mode = mode;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetSmartPerApp(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .smart_per_app_enabled = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetShowFloatingHud(v) => {
                self.store.active_profile_mut().platform.show_floating_hud = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetGameBypass(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .game_fullscreen_bypass = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetCtrlShiftToggle(v) => {
                self.store.active_profile_mut().platform.ctrl_shift_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetAltZToggle(v) => {
                self.store.active_profile_mut().platform.alt_z_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetAltShiftToggle(v) => {
                self.store.active_profile_mut().platform.alt_shift_toggle = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetEscRestore(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .esc_restore_raw_word = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetSoundFeedback(v) => {
                self.store
                    .active_profile_mut()
                    .platform
                    .sound_feedback_on_switch = v;
                self.sync_platform_and_save();
                Task::none()
            }
            Message::StartHotkeyRecord(target) => {
                self.recording_hotkey = Some(target);
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Hãy nhấn tổ hợp phím mới (Esc để huỷ)...",
                        "Press your new shortcut combination (Esc to cancel)...",
                    ),
                )
            }
            Message::CancelHotkeyRecord => {
                self.recording_hotkey = None;
                Task::none()
            }
            Message::ClearCustomHotkey(target) => {
                if self.recording_hotkey == Some(target) {
                    self.recording_hotkey = None;
                }
                let plat = &mut self.store.active_profile_mut().platform;
                match target {
                    HotkeyRecordTarget::ViToggle => {
                        plat.vi_toggle_custom_hotkey = None;
                    }
                    HotkeyRecordTarget::AiBar => {
                        plat.ai_hotkey = CustomHotkey {
                            enabled: false,
                            ..plat.ai_hotkey
                        };
                    }
                    HotkeyRecordTarget::QuickConvert => {
                        plat.quick_convert_hotkey = CustomHotkey {
                            enabled: false,
                            ..plat.quick_convert_hotkey
                        };
                    }
                }
                self.sync_platform_and_save();
                Task::none()
            }
            Message::ResetCustomHotkey(target) => {
                if self.recording_hotkey == Some(target) {
                    self.recording_hotkey = None;
                }
                let plat = &mut self.store.active_profile_mut().platform;
                match target {
                    HotkeyRecordTarget::ViToggle => {
                        plat.vi_toggle_custom_hotkey = None;
                    }
                    HotkeyRecordTarget::AiBar => {
                        plat.ai_hotkey = CustomHotkey::default_ai_bar();
                    }
                    HotkeyRecordTarget::QuickConvert => {
                        plat.quick_convert_hotkey = CustomHotkey::default_quick_convert();
                    }
                }
                self.sync_platform_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã đặt lại phím tắt mặc định.",
                        "Hotkey reset to default.",
                    ),
                )
            }
            Message::ReinstallHook => {
                if let Ok(guard) = self.service.lock()
                    && let Some(svc) = guard.as_ref()
                {
                    svc.reinstall_hook();
                }
                recheck_foreground_app(&self.shared);
                self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã làm mới bàn phím Hook thành công.",
                        "Keyboard hook reinstalled successfully.",
                    ),
                )
            }
            Message::PreviewFloatingHud => {
                if !self.platform().show_floating_hud {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Floating Caret HUD đang tắt — hãy bật trước để xem thử nhãn nổi.",
                            "Floating Caret HUD is disabled — enable it first to preview.",
                        ),
                    ));
                }
                let vi = self.runtime_vietnamese_enabled;
                self.shared.emit(PlatformEvent::ModeChanged {
                    vietnamese_enabled: vi,
                    app_exe: "minkey-preview".to_string(),
                    hud_point: None,
                    from_per_app_rule: true,
                });
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã hiển thị nhãn Floating HUD gần con trỏ.",
                        "Displayed Floating HUD preview near cursor.",
                    ),
                )
            }

            /* ---------------- Live Sandbox & Stats ---------------- */
            Message::SandboxTextChanged(val) => {
                self.sandbox_text = val;
                if let Some(last_word) = self
                    .sandbox_text
                    .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation())
                    .rev()
                    .find(|w| !w.is_empty())
                {
                    self.live_word = last_word.to_string();
                    self.live_breakdown = breakdown_utf8_word(last_word);
                } else {
                    self.live_word.clear();
                    self.live_breakdown = None;
                }
                Task::none()
            }
            Message::SandboxClear => {
                self.sandbox_text.clear();
                self.live_word.clear();
                self.live_breakdown = None;
                Task::none()
            }
            Message::SandboxInsertSample(sample) => {
                self.update(Message::SandboxTextChanged(sample.to_string()))
            }
            Message::ResetTypingStats => {
                self.store.typing_stats = TypingStats::default();
                self.persist_store();
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã đặt lại thống kê gõ phím.",
                        "Typing statistics reset.",
                    ),
                )
            }

            /* ---------------- Apps Tab ---------------- */
            Message::AppFilterChanged(f) => {
                self.app_filter = f;
                Task::none()
            }
            Message::NewAppExeChanged(s) => {
                self.new_app_exe = s;
                Task::none()
            }
            Message::NewAppRuleChanged(AppRuleOpt { value: rule, .. }) => {
                self.new_app_rule = rule;
                Task::none()
            }
            Message::PickAppExeRequested => {
                let title = tr(
                    is_vi,
                    "Chọn tệp ứng dụng (.exe)",
                    "Select Windows Application (.exe)",
                );
                let filter = tr(is_vi, "Ứng dụng Windows", "Windows Application");
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter(filter, &["exe"])
                            .pick_file()
                            .await;
                        handle.and_then(|f| {
                            f.path()
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|s| s.to_ascii_lowercase())
                        })
                    },
                    Message::AppExePicked,
                )
            }
            Message::AppExePicked(opt) => {
                if let Some(exe) = opt {
                    self.new_app_exe = exe;
                }
                Task::none()
            }
            Message::AddPerAppRule => {
                let exe = normalize_exe_input(&self.new_app_exe);
                if exe.is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập tên tệp .exe (ví dụ: code.exe) hoặc chọn từ nút Duyệt.",
                            "Enter an .exe name (e.g. code.exe) or pick via Browse.",
                        ),
                    ));
                }
                self.store
                    .active_profile_mut()
                    .platform
                    .per_app_rules
                    .insert(exe.clone(), self.new_app_rule);
                self.new_app_exe.clear();
                self.sync_platform_and_save();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu quy tắc cho {exe}.")
                    } else {
                        format!("Saved per-app rule for {exe}.")
                    },
                )
            }
            Message::SetPerAppRule(exe, AppRuleOpt { value: rule, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                if rule == AppInputRule::RememberLast {
                    self.store
                        .active_profile_mut()
                        .platform
                        .per_app_rules
                        .remove(&key);
                } else {
                    self.store
                        .active_profile_mut()
                        .platform
                        .per_app_rules
                        .insert(key, rule);
                }
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetPerAppCharset(exe, OptionalCharsetOpt { value: cs, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.charset = cs;
                prune_empty_override(
                    &mut self.store.active_profile_mut().platform.per_app_overrides,
                    &key,
                );
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetPerAppMethod(exe, OptionalMethodOpt { value: m, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.input_method = m;
                prune_empty_override(
                    &mut self.store.active_profile_mut().platform.per_app_overrides,
                    &key,
                );
                self.sync_platform_and_save();
                Task::none()
            }
            Message::SetPerAppSnippets(exe, OptionalSnippetsOpt { value: sn, .. }) => {
                let key = exe.trim().to_ascii_lowercase();
                let ov = self
                    .store
                    .active_profile_mut()
                    .platform
                    .per_app_overrides
                    .entry(key.clone())
                    .or_default();
                ov.snippets_enabled = sn;
                prune_empty_override(
                    &mut self.store.active_profile_mut().platform.per_app_overrides,
                    &key,
                );
                self.sync_platform_and_save();
                Task::none()
            }
            Message::RemovePerAppRule(exe) => {
                let key = exe.trim().to_ascii_lowercase();
                let plat = &mut self.store.active_profile_mut().platform;
                plat.per_app_rules.remove(&key);
                plat.per_app_overrides.remove(&key);
                self.sync_platform_and_save();
                Task::none()
            }
            Message::AppIconLoaded(key, bytes) => {
                self.icon_loading.remove(&key);
                if let Some(raw) = bytes {
                    self.icon_failed_attempts.remove(&key);
                    // Evict stale icon cache entries beyond `MAX_APP_ICON_CACHE`
                    if self.app_icons.len() >= MAX_APP_ICON_CACHE
                        && !self.app_icons.contains_key(&key)
                    {
                        let keep: HashSet<String> = self
                            .recent_apps
                            .iter()
                            .map(|a| a.exe_name.to_ascii_lowercase())
                            .collect();
                        if let Some(evict) = self
                            .app_icons
                            .keys()
                            .find(|k| !keep.contains(*k))
                            .or_else(|| self.app_icons.keys().next())
                            .cloned()
                        {
                            self.app_icons.remove(&evict);
                        }
                    }
                    self.app_icons
                        .insert(key, iced_image::Handle::from_bytes(raw));
                } else {
                    let tries = self.icon_failed_attempts.entry(key).or_insert(0);
                    *tries = tries.saturating_add(1);
                }
                Task::none()
            }
            _ => return None,
        };
        Some(task)
    }

    pub(super) fn queue_app_icons_load(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for app in &self.recent_apps {
            let key = app.exe_name.to_ascii_lowercase();
            let failed_tries = self.icon_failed_attempts.get(&key).copied().unwrap_or(0);
            if app.exe_path.is_empty()
                || self.app_icons.contains_key(&key)
                || self.icon_loading.contains(&key)
                || failed_tries >= 2
            {
                continue;
            }
            self.icon_loading.insert(key.clone());
            let path = app.exe_path.clone();
            tasks.push(Task::perform(
                async move {
                    let bytes = tokio::task::spawn_blocking(move || get_app_icon_png_bytes(&path))
                        .await
                        .ok()
                        .flatten();
                    (key, bytes)
                },
                |(k, b)| Message::AppIconLoaded(k, b),
            ));
        }
        Task::batch(tasks)
    }
}
