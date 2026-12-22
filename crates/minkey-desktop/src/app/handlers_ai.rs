use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use iced::futures::SinkExt;
use iced::widget::text_editor;
use iced::{Point, Size, Task, window};
use minkey_ai::{
    AiQuickAction, AiRuntimeConfig, CancelToken, build_web_companion_prompt,
    build_web_companion_url, delete_api_key, detect_cli_status, has_api_key,
    launch_cli_login_terminal, list_ollama_models, run_inline_action_cancellable,
    run_inline_action_streaming_cancellable, save_api_key, test_provider_connection,
    validate_ai_endpoint_url,
};
use minkey_platform_win::{
    CapturedSelection, clamp_hud_to_monitor_sized, commit_inline_replacement,
    get_monitor_dpi_at_point, open_url_unelevated, query_caret_or_cursor_point,
    read_clipboard_text, refocus_window, set_window_position_physical, write_clipboard_text,
};

use crate::config_store::AiPromptPreset;
use crate::i18n::{action_short_label, tr};

use super::messages::{
    Message, ToastTone, WindowKind, default_endpoint_for_provider, default_model_for_provider,
    editor_text_trimmed_end_nl,
};
use super::{MinKeyApp, load_app_window_icon};

const VAULT_PROVIDERS: [&str; 3] = ["gemini", "openai", "ollama"];

impl MinKeyApp {
    pub fn provider_has_api_key(&self, provider: &str) -> bool {
        self.provider_api_keys
            .get(provider)
            .copied()
            .unwrap_or_else(|| {
                self.active_profile().ai.provider == provider
                    && self.active_profile().ai.has_api_key
            })
    }

    pub(super) fn refresh_vault_key_states_async() -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    let mut map = HashMap::with_capacity(VAULT_PROVIDERS.len());
                    for p in VAULT_PROVIDERS {
                        map.insert(p.to_string(), has_api_key(p));
                    }
                    map
                })
                .await
                .unwrap_or_default()
            },
            Message::VaultKeyStatesLoaded,
        )
    }

    pub(super) fn schedule_ai_debounced_save(&mut self) -> Task<Message> {
        self.ai_save_seq = self.ai_save_seq.wrapping_add(1);
        let seq = self.ai_save_seq;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(400)).await;
                seq
            },
            Message::AiDebouncedSave,
        )
    }

    /// Cancels any active AI HTTP stream or CLI subprocess and advances the request sequence ID.
    pub(super) fn cancel_active_ai_request(&mut self) {
        if let Some(tok) = self.ai_bar_cancel.take() {
            tok.cancel();
        }
        self.ai_bar_request_seq = self.ai_bar_request_seq.wrapping_add(1);
        self.ai_bar_busy = false;
    }

    pub(super) fn open_ai_bar_with_capture(
        &mut self,
        captured: Option<CapturedSelection>,
    ) -> Task<Message> {
        // Cancel any previously in-flight stream/CLI child BEFORE opening new capture!
        self.cancel_active_ai_request();

        if let Some(cap) = captured {
            let mut target_hwnd = self.shared.current_fg_hwnd();
            if cap.target_hwnd != 0 {
                target_hwnd = cap.target_hwnd;
            }
            let selected_text = cap.selected_text.trim().to_string();
            self.ai_bar_target_hwnd = target_hwnd;
            self.ai_bar_has_selection = !selected_text.is_empty();
            self.ai_bar_source_content = text_editor::Content::with_text(&selected_text);
            self.ai_bar_anchor = Some(cap.anchor_point);
        } else {
            self.ai_bar_target_hwnd = 0;
            self.ai_bar_has_selection = false;
            if self.ai_bar_source_content.text().trim().is_empty() {
                self.ai_bar_source_content = text_editor::Content::with_text(
                    "Hom nay troi dep qua, chung ta cung thu nghiem MinKey AI nhe!",
                );
            }
            self.ai_bar_anchor = None;
        }

        self.ai_bar_custom_prompt.clear();
        self.ai_bar_result = None;
        self.ai_bar_result_content = text_editor::Content::new();
        self.ai_bar_elapsed_ms = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;
        self.ai_bar_last_web_prompt = None;
        self.ai_bar_copied_feedback = false;

        if let Some(id) = self.ai_bar_id {
            let anchor = self.ai_bar_anchor;
            let pos_task = Self::position_ai_bar_near_caret(id, anchor);
            return Task::batch([pos_task, window::gain_focus(id)]);
        }

        let initial_pos = if let Some((ax, ay)) = self.ai_bar_anchor {
            let dpi = get_monitor_dpi_at_point(ax, ay);
            let scale = (dpi as f32 / 96.0).max(1.0);
            let phys_w = (620.0 * scale).round() as i32;
            let phys_h = (470.0 * scale).round() as i32;
            let (px, py) = clamp_hud_to_monitor_sized(ax, ay + 18, phys_w, phys_h);
            window::Position::Specific(Point::new(px as f32 / scale, py as f32 / scale))
        } else {
            window::Position::Centered
        };

        let settings = window::Settings {
            size: Size::new(620.0, 470.0),
            min_size: Some(Size::new(540.0, 400.0)),
            position: initial_pos,
            resizable: false,
            decorations: false,
            transparent: false,
            visible: true,
            level: window::Level::AlwaysOnTop,
            icon: load_app_window_icon(),
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                drag_and_drop: false,
                skip_taskbar: true,
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
            },
            ..window::Settings::default()
        };

        self.note_gpu_window_opening();
        let (id, open_task) = window::open(settings);
        self.windows.insert(id, WindowKind::AiBar);
        self.ai_bar_id = Some(id);
        open_task.map(Message::WindowOpened)
    }

    pub(super) fn position_ai_bar_near_caret(
        id: window::Id,
        pre_anchor: Option<(i32, i32)>,
    ) -> Task<Message> {
        let anchor = pre_anchor.unwrap_or_else(query_caret_or_cursor_point);
        let dpi = get_monitor_dpi_at_point(anchor.0, anchor.1);
        let scale = (dpi as f32 / 96.0).max(1.0);
        let phys_w = (620.0 * scale).round() as i32;
        let phys_h = (470.0 * scale).round() as i32;
        let (x, y) = clamp_hud_to_monitor_sized(anchor.0, anchor.1 + 18, phys_w, phys_h);

        window::run(id, move |w| {
            use iced::window::raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                set_window_position_physical(win32.hwnd.get(), x, y);
            }
        })
        .map(|()| Message::NoOp)
    }

    pub(super) fn close_ai_bar_window_ex(&mut self, should_refocus: bool) -> Task<Message> {
        let target = self.ai_bar_target_hwnd;
        self.ai_bar_target_hwnd = 0;
        self.cancel_active_ai_request();
        if let Some(id) = self.ai_bar_id.take() {
            self.windows.remove(&id);
            if should_refocus && target != 0 {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(30));
                    refocus_window(target);
                });
            }
            return window::close(id);
        }
        Task::none()
    }

    pub(super) fn run_ai_bar_action(&mut self, action: AiQuickAction) -> Task<Message> {
        let is_vi = self.ui_is_vi();
        let ai = self.active_profile().ai.clone();
        let source = editor_text_trimmed_end_nl(&self.ai_bar_source_content);
        let is_custom = matches!(action, AiQuickAction::Custom { .. });
        if source.trim().is_empty() && !is_custom {
            self.ai_bar_error = Some(
                tr(
                    is_vi,
                    "Hãy bôi đen văn bản trước khi nhấn phím tắt AI hoặc nhập nội dung vào ô trên.",
                    "Select text before pressing the AI shortcut or enter text above.",
                )
                .to_string(),
            );
            return Task::none();
        }
        self.ai_bar_last_action = Some(action.clone());

        // Web Companion mode: zero WebView — copy prompt & open default browser (de-elevated)!
        if matches!(ai.provider.as_str(), "gemini_web" | "chatgpt_web") {
            let prompt = build_web_companion_prompt(&action, &source);
            let _ = write_clipboard_text(&prompt);
            let url = build_web_companion_url(&ai.provider, &prompt);
            match open_url_unelevated(&url) {
                Ok(()) => {
                    let label = if ai.provider == "chatgpt_web" {
                        "ChatGPT Web"
                    } else {
                        "Gemini Web"
                    };
                    self.ai_bar_web_handoff = Some(label.to_string());
                    self.ai_bar_last_web_prompt = Some(prompt);
                    self.ai_bar_result = None;
                    self.ai_bar_result_content = text_editor::Content::new();
                    self.ai_bar_error = None;
                }
                Err(e) => {
                    self.ai_bar_error = Some(if is_vi {
                        format!("Không thể mở trình duyệt mặc định: {e}")
                    } else {
                        format!("Failed to open default browser: {e}")
                    });
                }
            }
            return Task::none();
        }

        // Cancel any previous request & allocate fresh CancelToken for real HTTP/CLI cancellation!
        self.cancel_active_ai_request();
        let seq = self.ai_bar_request_seq;
        let cancel_token = CancelToken::new();
        self.ai_bar_cancel = Some(cancel_token.clone());
        self.ai_bar_busy = true;
        self.ai_bar_result = None;
        self.ai_bar_result_content = text_editor::Content::new();
        self.ai_bar_elapsed_ms = None;
        self.ai_bar_error = None;
        self.ai_bar_web_handoff = None;
        self.ai_bar_copied_feedback = false;

        let runtime_cfg = AiRuntimeConfig {
            provider: ai.provider.clone(),
            model: ai.model,
            endpoint_url: ai.endpoint_url,
        };

        let supports_streaming = matches!(ai.provider.as_str(), "gemini" | "openai" | "ollama");
        if supports_streaming {
            Task::run(
                iced::stream::channel(256, async move |mut sender| {
                    // Use an unbounded tokio channel + lossless `.send().await` pump so fast SSE tokens
                    // NEVER silently drop chunks when UI frames are briefly busy!
                    let (delta_tx, mut delta_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                    let mut forward_sender = sender.clone();
                    let pump = tokio::spawn(async move {
                        while let Some(mut chunk) = delta_rx.recv().await {
                            // Coalesce immediately available queued deltas into one UI update
                            while let Ok(more) = delta_rx.try_recv() {
                                chunk.push_str(&more);
                            }
                            if forward_sender
                                .send(Message::AiBarStreamDelta(seq, chunk))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    });

                    let res = run_inline_action_streaming_cancellable(
                        &runtime_cfg,
                        &action,
                        &source,
                        Some(&cancel_token),
                        |chunk| {
                            let _ = delta_tx.send(chunk.to_string());
                        },
                    )
                    .await
                    .map(|r| (r.output_text, r.elapsed_ms))
                    .map_err(|e| e.to_string());

                    drop(delta_tx);
                    let _ = pump.await;
                    let _ = sender.send(Message::AiBarStreamFinished(seq, res)).await;
                }),
                |m| m,
            )
        } else {
            Task::perform(
                async move {
                    run_inline_action_cancellable(
                        &runtime_cfg,
                        &action,
                        &source,
                        Some(&cancel_token),
                    )
                    .await
                    .map(|r| (r.output_text, r.elapsed_ms))
                    .map_err(|e| e.to_string())
                },
                move |res| Message::AiBarStreamFinished(seq, res),
            )
        }
    }

    pub(super) fn handle_ai_message(&mut self, message: Message) -> Option<Task<Message>> {
        let is_vi = self.ui_is_vi();
        let task = match message {
            Message::SetAiEnabled(v) => {
                self.store.active_profile_mut().ai.enabled = v;
                self.shared.set_ai_hotkey_enabled(v);
                self.persist_store();
                Task::none()
            }
            Message::SetAiProvider(provider) => {
                let default_model = default_model_for_provider(&provider);
                let default_ep = default_endpoint_for_provider(&provider);
                let has_key = self.provider_has_api_key(&provider);
                let ai = &mut self.store.active_profile_mut().ai;
                ai.switch_provider(provider.clone(), default_model, default_ep);
                ai.has_api_key = has_key;
                self.ai_api_key_input.clear();
                self.ai_test_feedback = None;
                self.persist_store();
                let mut tasks = vec![Self::refresh_vault_key_states_async()];
                if provider == "ollama" && self.ollama_models.is_empty() {
                    tasks.push(self.update(Message::RefreshOllamaModels));
                }
                Task::batch(tasks)
            }
            Message::SetAiModel(m) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.model = m;
                ai.sync_active_slot();
                self.schedule_ai_debounced_save()
            }
            Message::SetAiEndpoint(ep) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.endpoint_url = ep;
                ai.sync_active_slot();
                self.schedule_ai_debounced_save()
            }
            Message::AiDebouncedSave(seq) => {
                if self.ai_save_seq == seq {
                    self.persist_store();
                }
                Task::none()
            }
            Message::AiApiKeyInputChanged(k) => {
                self.ai_api_key_input = k;
                Task::none()
            }
            Message::SaveAiApiKey => {
                let provider = self.active_profile().ai.provider.clone();
                let secret = self.ai_api_key_input.trim().to_string();
                if secret.is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Vui lòng nhập API Key trước khi lưu.",
                            "Please enter an API Key before saving.",
                        ),
                    ));
                }
                let prov_clone = provider.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            save_api_key(&prov_clone, &secret).map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("Vault task error: {e}")));
                        (provider, res)
                    },
                    |(p, r)| Message::VaultKeySaved(p, r),
                )
            }
            Message::VaultKeySaved(provider, res) => match res {
                Ok(()) => {
                    self.provider_api_keys.insert(provider.clone(), true);
                    if self.active_profile().ai.provider == provider {
                        self.store.active_profile_mut().ai.has_api_key = true;
                    }
                    self.ai_api_key_input.clear();
                    self.persist_store();
                    self.show_toast(
                        ToastTone::Ok,
                        tr(
                            is_vi,
                            "Đã mã hoá và lưu API Key vào Windows Credential Manager.",
                            "Encrypted and saved API Key to Windows Credential Manager.",
                        ),
                    )
                }
                Err(e) => self.show_toast(ToastTone::Err, e),
            },
            Message::DeleteAiApiKey => {
                let provider = self.active_profile().ai.provider.clone();
                let prov_clone = provider.clone();
                Task::perform(
                    async move {
                        let _ =
                            tokio::task::spawn_blocking(move || delete_api_key(&prov_clone)).await;
                        provider
                    },
                    Message::VaultKeyDeleted,
                )
            }
            Message::VaultKeyDeleted(provider) => {
                self.provider_api_keys.insert(provider.clone(), false);
                if self.active_profile().ai.provider == provider {
                    self.store.active_profile_mut().ai.has_api_key = false;
                }
                self.persist_store();
                self.show_toast(
                    ToastTone::Info,
                    tr(
                        is_vi,
                        "Đã xoá API Key khỏi Windows Vault.",
                        "Removed API Key from Windows Vault.",
                    ),
                )
            }
            Message::VaultKeyStatesLoaded(map) => {
                let active_prov = self.active_profile().ai.provider.clone();
                if let Some(&has_key) = map.get(&active_prov) {
                    self.store.active_profile_mut().ai.has_api_key = has_key;
                }
                self.provider_api_keys = map;
                Task::none()
            }
            Message::TestAiConnection => {
                let ai = self.active_profile().ai.clone();
                // Always enforce HTTPS for remote endpoints (localhost HTTP is allowed automatically)
                if matches!(ai.provider.as_str(), "openai" | "ollama" | "gemini")
                    && !ai.endpoint_url.trim().is_empty()
                    && let Err(e) = validate_ai_endpoint_url(&ai.endpoint_url, false)
                {
                    self.ai_test_feedback = Some((false, e.to_string()));
                    return Some(Task::none());
                }
                self.ai_testing = true;
                self.ai_test_feedback = None;
                let runtime_cfg = AiRuntimeConfig {
                    provider: ai.provider,
                    model: ai.model,
                    endpoint_url: ai.endpoint_url,
                };
                Task::perform(
                    async move {
                        test_provider_connection(&runtime_cfg)
                            .await
                            .map(|r| {
                                if is_vi {
                                    format!(
                                        "Kết nối thành công ({} ms) · {}",
                                        r.elapsed_ms, r.model
                                    )
                                } else {
                                    format!(
                                        "Connected successfully ({} ms) · {}",
                                        r.elapsed_ms, r.model
                                    )
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::AiTestConnectionFinished,
                )
            }
            Message::AiTestConnectionFinished(res) => {
                self.ai_testing = false;
                match res {
                    Ok(msg) => self.ai_test_feedback = Some((true, msg)),
                    Err(e) => self.ai_test_feedback = Some((false, e)),
                }
                Task::none()
            }
            Message::RefreshOllamaModels => {
                if self.ollama_scanning {
                    return Some(Task::none());
                }
                self.ollama_scanning = true;
                let ep = self.active_profile().ai.endpoint_url.clone();
                Task::perform(
                    async move { list_ollama_models(&ep).await.map_err(|e| e.to_string()) },
                    Message::OllamaModelsLoaded,
                )
            }
            Message::OllamaModelsLoaded(res) => {
                self.ollama_scanning = false;
                match res {
                    Ok(models) => {
                        let count = models.len();
                        self.ollama_models = models;
                        if count == 0 {
                            return Some(self.show_toast(
                                ToastTone::Warn,
                                tr(
                                    is_vi,
                                    "Ollama đang chạy nhưng chưa kéo model nào (chạy `ollama pull qwen2.5:7b`).",
                                    "Ollama is running with no pulled models (run `ollama pull qwen2.5:7b`).",
                                ),
                            ));
                        }
                        self.show_toast(
                            ToastTone::Ok,
                            if is_vi {
                                format!("Đã quét thấy {count} model Ollama đang có sẵn.")
                            } else {
                                format!("Discovered {count} local Ollama models.")
                            },
                        )
                    }
                    Err(e) => self.show_toast(ToastTone::Warn, e),
                }
            }
            Message::SelectOllamaModel(model) => {
                let ai = &mut self.store.active_profile_mut().ai;
                ai.model = model.clone();
                ai.sync_active_slot();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã chọn model Ollama: {model}")
                    } else {
                        format!("Selected Ollama model: {model}")
                    },
                )
            }
            Message::AiPresetNameChanged(s) => {
                self.ai_preset_name_input = s;
                Task::none()
            }
            Message::AiPresetInstrChanged(s) => {
                self.ai_preset_instr_input = s;
                Task::none()
            }
            Message::AddAiPreset => {
                let name = self.ai_preset_name_input.trim().to_string();
                let instruction = self.ai_preset_instr_input.trim().to_string();
                if name.is_empty() || instruction.is_empty() {
                    return Some(self.show_toast(
                        ToastTone::Warn,
                        tr(
                            is_vi,
                            "Hãy nhập cả tên Preset và câu lệnh hướng dẫn cho AI.",
                            "Enter both a preset name and an instruction for AI.",
                        ),
                    ));
                }
                let id = format!("preset_{}", chrono::Local::now().timestamp_millis());
                self.store
                    .active_profile_mut()
                    .ai
                    .presets
                    .push(AiPromptPreset {
                        id,
                        name: name.clone(),
                        instruction,
                    });
                self.ai_preset_name_input.clear();
                self.ai_preset_instr_input.clear();
                self.persist_store();
                self.show_toast(
                    ToastTone::Ok,
                    if is_vi {
                        format!("Đã lưu Preset AI \"{name}\".")
                    } else {
                        format!("Saved AI preset \"{name}\".")
                    },
                )
            }
            Message::DeleteAiPreset(id) => {
                self.store
                    .active_profile_mut()
                    .ai
                    .presets
                    .retain(|p| p.id != id);
                self.persist_store();
                Task::none()
            }
            Message::RefreshCliStatus => Task::perform(
                async {
                    tokio::task::spawn_blocking(detect_cli_status)
                        .await
                        .unwrap_or_default()
                },
                Message::CliStatusLoaded,
            ),
            Message::CliStatusLoaded(status) => {
                self.cli_status = status;
                Task::none()
            }
            Message::LaunchCliLogin(provider) => match launch_cli_login_terminal(&provider) {
                Ok(()) => self.show_toast(
                    ToastTone::Ok,
                    tr(
                        is_vi,
                        "Đã mở cửa sổ Terminal (quyền Standard User) để đăng nhập CLI OAuth.",
                        "Opened Standard-User Terminal for CLI OAuth sign-in.",
                    ),
                ),
                Err(e) => self.show_toast(ToastTone::Err, e),
            },
            Message::OpenAiBar => self.open_ai_bar_with_capture(None),
            Message::AiBarCapturedAndOpen(cap) => self.open_ai_bar_with_capture(Some(cap)),
            Message::CloseAiBar => self.close_ai_bar_window_ex(true),
            Message::AiBarSourceAction(action) => {
                self.ai_bar_source_content.perform(action);
                Task::none()
            }
            Message::AiBarResultAction(action) => {
                // Keep streaming result strictly read-only while tokens are arriving!
                if self.ai_bar_busy && action.is_edit() {
                    return Some(Task::none());
                }
                self.ai_bar_result_content.perform(action);
                if self.ai_bar_result.is_some() {
                    self.ai_bar_result =
                        Some(editor_text_trimmed_end_nl(&self.ai_bar_result_content));
                }
                Task::none()
            }
            Message::AiBarCustomPromptChanged(s) => {
                self.ai_bar_custom_prompt = s;
                Task::none()
            }
            Message::AiBarRunCustom => {
                let instr = self.ai_bar_custom_prompt.trim().to_string();
                if instr.is_empty() {
                    return Some(Task::none());
                }
                self.run_ai_bar_action(AiQuickAction::Custom { instruction: instr })
            }
            Message::AiBarRunAction(action) => self.run_ai_bar_action(action),
            Message::AiBarStreamDelta(seq, delta) => {
                if seq != self.ai_bar_request_seq || !self.ai_bar_busy {
                    return Some(Task::none());
                }
                let buf = self.ai_bar_result.get_or_insert_with(String::new);
                buf.push_str(&delta);
                // Incremental O(|delta|) append instead of O(N²) full content rebuild!
                self.ai_bar_result_content
                    .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                self.ai_bar_result_content
                    .perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                        Arc::new(delta),
                    )));
                Task::none()
            }
            Message::AiBarStreamFinished(seq, res) => {
                if seq != self.ai_bar_request_seq {
                    return Some(Task::none());
                }
                self.ai_bar_busy = false;
                self.ai_bar_cancel = None;
                match res {
                    Ok((text_out, ms)) => {
                        self.ai_bar_result_content = text_editor::Content::with_text(&text_out);
                        self.ai_bar_result = Some(text_out.clone());
                        self.ai_bar_elapsed_ms = Some(ms);
                        self.ai_bar_error = None;
                        let label = self
                            .ai_bar_last_action
                            .as_ref()
                            .map(|a| action_short_label(a, is_vi))
                            .unwrap_or_else(|| "AI".to_string());
                        self.ai_bar_history.insert(0, (label, text_out));
                        self.ai_bar_history.truncate(10);
                    }
                    Err(e) => {
                        self.ai_bar_error = Some(e);
                    }
                }
                Task::none()
            }
            Message::AiBarCancel => {
                self.cancel_active_ai_request();
                self.ai_bar_error =
                    Some(tr(is_vi, "Đã huỷ yêu cầu AI.", "AI request cancelled.").to_string());
                Task::none()
            }
            Message::AiBarRetry => {
                if let Some(action) = self.ai_bar_last_action.clone() {
                    return Some(self.run_ai_bar_action(action));
                }
                Task::none()
            }
            Message::AiBarClearResult => {
                self.ai_bar_result = None;
                self.ai_bar_result_content = text_editor::Content::new();
                self.ai_bar_elapsed_ms = None;
                self.ai_bar_error = None;
                self.ai_bar_web_handoff = None;
                self.ai_bar_copied_feedback = false;
                Task::none()
            }
            Message::AiBarRestoreHistory(idx) => {
                if let Some((_, output)) = self.ai_bar_history.get(idx).cloned() {
                    self.ai_bar_result_content = text_editor::Content::with_text(&output);
                    self.ai_bar_result = Some(output);
                    self.ai_bar_error = None;
                    self.ai_bar_web_handoff = None;
                }
                Task::none()
            }
            Message::AiBarCommitResult => {
                let output = editor_text_trimmed_end_nl(&self.ai_bar_result_content);
                if output.is_empty() {
                    return Some(Task::none());
                }
                let target = self.ai_bar_target_hwnd;
                let close_task = self.close_ai_bar_window_ex(false);
                if target != 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        let _ = commit_inline_replacement(target, &output);
                    });
                } else {
                    let _ = write_clipboard_text(&output);
                }
                close_task
            }
            Message::AiBarCopyResult => {
                let output = editor_text_trimmed_end_nl(&self.ai_bar_result_content);
                if !output.is_empty() {
                    let _ = write_clipboard_text(&output);
                    self.ai_bar_copied_feedback = true;
                    return Some(Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_millis(1800)).await;
                        },
                        |()| Message::AiBarClearCopiedBadge,
                    ));
                }
                Task::none()
            }
            Message::AiBarClearCopiedBadge => {
                self.ai_bar_copied_feedback = false;
                Task::none()
            }
            Message::AiBarCommitClipboardWeb => {
                let clip = read_clipboard_text().unwrap_or_default();
                if clip.trim().is_empty() {
                    self.ai_bar_error = Some(
                        tr(
                            is_vi,
                            "Clipboard đang trống — hãy nhấn Copy câu trả lời trên trình duyệt trước.",
                            "Clipboard is empty — copy the AI response in your browser first.",
                        )
                        .to_string(),
                    );
                    return Some(Task::none());
                }
                if self
                    .ai_bar_last_web_prompt
                    .as_deref()
                    .is_some_and(|p| p.trim() == clip.trim())
                {
                    self.ai_bar_error = Some(
                        tr(
                            is_vi,
                            "Clipboard vẫn đang chứa prompt gốc của MinKey — hãy sao chép câu trả lời từ AI trên trình duyệt trước khi dán!",
                            "Clipboard still contains MinKey's prompt — copy the AI answer from your browser first!",
                        )
                        .to_string(),
                    );
                    return Some(Task::none());
                }
                let target = self.ai_bar_target_hwnd;
                let close_task = self.close_ai_bar_window_ex(false);
                if target != 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        let _ = commit_inline_replacement(target, &clip);
                    });
                }
                close_task
            }
            _ => return None,
        };
        Some(task)
    }
}
