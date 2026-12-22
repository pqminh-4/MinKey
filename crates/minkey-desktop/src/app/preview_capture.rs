use std::time::Duration;

use iced::{Task, window};
use minkey_core::{Charset, InputMethod, SyllableBreakdown};

use super::MinKeyApp;
use super::messages::{Message, NavTab, SystemSubTab};

impl MinKeyApp {
    pub(super) fn handle_preview_capture_tick(&mut self) -> Task<Message> {
        let Some(dash_id) = self.dashboard_id else {
            return Task::none();
        };
        match self.capture_step {
            0 => {
                self.store.ui_theme = "vision_glass".to_string();
                self.store.ui_accent = "indigo".to_string();
                self.store.active_profile_mut().engine.input_method = InputMethod::Telex;
                self.store.active_profile_mut().engine.charset = Charset::Unicode;
                self.store
                    .active_profile_mut()
                    .platform
                    .game_fullscreen_bypass = false;
                self.refresh_backdrop();
                self.active_tab = NavTab::Control;
                self.live_word = "tiếng".to_string();
                self.live_breakdown = Some(SyllableBreakdown {
                    initial: "t".to_string(),
                    medial: String::new(),
                    nucleus: "iê".to_string(),
                    coda: "ng".to_string(),
                    tone: minkey_core::Tone::Sac,
                });
                self.sandbox_text = "Tiếng Việt mượt mà".to_string();
                self.last_latency_us = 14;
                self.capture_step = 1;
                Task::batch([
                    self.apply_dashboard_backdrop(),
                    Task::perform(
                        async { tokio::time::sleep(Duration::from_millis(350)).await },
                        |()| Message::CapturePreviewTick,
                    ),
                ])
            }
            1 => {
                self.capture_step = 2;
                window::screenshot(dash_id)
                    .map(|s| Message::CapturePreviewSaved("vision_glass_dark.png".to_string(), s))
            }
            2 => {
                self.store.ui_theme = "vision_glass_light".to_string();
                self.refresh_backdrop();
                self.active_tab = NavTab::Control;
                self.capture_step = 3;
                Task::batch([
                    self.apply_dashboard_backdrop(),
                    Task::perform(
                        async { tokio::time::sleep(Duration::from_millis(350)).await },
                        |()| Message::CapturePreviewTick,
                    ),
                ])
            }
            3 => {
                self.capture_step = 4;
                window::screenshot(dash_id)
                    .map(|s| Message::CapturePreviewSaved("vision_glass_light.png".to_string(), s))
            }
            4 => {
                self.store.ui_theme = "vision_glass".to_string();
                self.refresh_backdrop();
                self.active_tab = NavTab::System;
                self.system_sub_tab = SystemSubTab::PerformanceTheme;
                self.capture_step = 5;
                Task::batch([
                    self.apply_dashboard_backdrop(),
                    Task::perform(
                        async { tokio::time::sleep(Duration::from_millis(350)).await },
                        |()| Message::CapturePreviewTick,
                    ),
                ])
            }
            5 => {
                self.capture_step = 6;
                window::screenshot(dash_id)
                    .map(|s| Message::CapturePreviewSaved("vision_glass_system.png".to_string(), s))
            }
            _ => self.update(Message::QuitApp),
        }
    }

    pub(super) fn handle_preview_capture_saved(
        &mut self,
        filename: String,
        shot: iced::window::Screenshot,
    ) -> Task<Message> {
        if let Some(dir) = &self.capture_preview_dir {
            let _ = std::fs::create_dir_all(dir);
            let path = dir.join(&filename);
            let _ = image::save_buffer(
                &path,
                &shot.rgba,
                shot.size.width,
                shot.size.height,
                image::ColorType::Rgba8,
            );
        }
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(200)).await },
            |()| Message::CapturePreviewTick,
        )
    }
}
