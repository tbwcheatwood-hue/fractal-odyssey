//! Shared AI connection controls used by the AI Director and AI Lab modals.
//! Keeping this in one place gives both modals the same safety warnings,
//! connection test, request log and persistence behavior.

use crate::ai::{AiProvider, MAX_TIMEOUT_S};
use crate::app::AiWorkerKind;
use crate::ui::*;
use eframe::egui;
use egui::RichText;

pub(crate) struct AiConnectionEdit<'a> {
    pub provider: &'a mut AiProvider,
    pub base: &'a mut String,
    pub model: &'a mut String,
    pub api_key: &'a mut String,
    pub allow_remote: &'a mut bool,
    pub ca_cert_path: &'a mut String,
    pub timeout_s: &'a mut u64,
}

#[derive(Default)]
pub(crate) struct AiConnectionAction {
    pub new_provider: Option<AiProvider>,
    pub remote_changed: bool,
    pub refresh_models: bool,
    pub test_connection: bool,
    pub cancel: bool,
    pub config_changed: bool,
    pub clear_log: bool,
}

pub(crate) fn status_is_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("could not")
        || lower.contains("failed")
        || lower.contains("error")
        || lower.contains("not supported")
        || lower.contains("no models")
        || lower.contains("returned no models")
        || lower.contains("invalid")
        || lower.contains("cancelled")
        || lower.contains("required")
}

/// Render the provider, endpoint, network safety, connection test and request
/// log controls. Both AI modals call this function.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ai_connection_ui(
    ui: &mut egui::Ui,
    edit: &mut AiConnectionEdit<'_>,
    models: &[String],
    models_status: &str,
    test_status: &str,
    request_log: &[String],
    pending: AiWorkerKind,
    busy: bool,
    id_salt: &str,
) -> AiConnectionAction {
    let mut action = AiConnectionAction::default();
    section(ui, "MODEL CONNECTION");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Provider").size(12.5).color(C_DIM));
        ui.add_enabled_ui(
            !busy && pending != AiWorkerKind::Models && pending != AiWorkerKind::Test,
            |ui| {
                for p in AiProvider::ALL {
                    if ui.selectable_label(*edit.provider == p, p.name()).clicked()
                        && *edit.provider != p
                    {
                        action.new_provider = Some(p);
                    }
                }
            },
        );
        if pending == AiWorkerKind::Models {
            ui.spinner();
            dim(ui, "Discovering models…");
        } else if pending == AiWorkerKind::Test {
            ui.spinner();
            dim(ui, "Testing connection…");
        } else {
            if ui
                .add_enabled(!busy, egui::Button::new("Refresh models"))
                .clicked()
            {
                action.refresh_models = true;
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Test connection"))
                .clicked()
            {
                action.test_connection = true;
            }
        }
        if (pending == AiWorkerKind::Models || pending == AiWorkerKind::Test)
            && ui.button("Cancel").clicked()
        {
            action.cancel = true;
        }
    });
    egui::Grid::new(format!("{id_salt}_cfg"))
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Endpoint base URL").size(12.5).color(C_DIM));
            if ui
                .add_enabled(
                    !busy,
                    egui::TextEdit::singleline(edit.base)
                        .desired_width(460.0)
                        .hint_text("http://127.0.0.1:1234/v1"),
                )
                .changed()
            {
                action.config_changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Model").size(12.5).color(C_DIM));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::TextEdit::singleline(edit.model).desired_width(250.0),
                    )
                    .changed()
                {
                    action.config_changed = true;
                }
                if !models.is_empty() {
                    egui::ComboBox::from_id_salt(format!("{id_salt}_model_combo"))
                        .width(200.0)
                        .selected_text(truncate_text(edit.model, 28))
                        .show_ui(ui, |ui| {
                            for m in models {
                                if ui.selectable_label(*edit.model == *m, m).clicked() {
                                    *edit.model = m.clone();
                                    action.config_changed = true;
                                }
                            }
                        });
                }
            });
            ui.end_row();
            ui.label(RichText::new("API key (optional)").size(12.5).color(C_DIM));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::TextEdit::singleline(edit.api_key)
                            .password(true)
                            .desired_width(300.0)
                            .hint_text("not saved; sent only to this endpoint"),
                    )
                    .changed()
                {
                    action.config_changed = true;
                }
                dim(ui, "Never saved to project files.");
            });
            ui.end_row();
            ui.label(RichText::new("Network access").size(12.5).color(C_DIM));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Checkbox::new(
                            edit.allow_remote,
                            "Allow LAN, HTTPS and cloud endpoints",
                        ),
                    )
                    .changed()
                {
                    action.remote_changed = true;
                    action.config_changed = true;
                }
                dim(ui, "Off by default: only loopback HTTP is allowed.");
            });
            ui.end_row();
            ui.label(
                RichText::new("Trusted CA (optional)")
                    .size(12.5)
                    .color(C_DIM),
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy && *edit.allow_remote,
                        egui::TextEdit::singleline(edit.ca_cert_path)
                            .desired_width(300.0)
                            .hint_text("path to a PEM certificate for LAN HTTPS"),
                    )
                    .changed()
                {
                    action.config_changed = true;
                }
                dim(ui, "Certificate blocks only; used only for HTTPS.");
            });
            ui.end_row();
            ui.label(RichText::new("Timeout (s)").size(12.5).color(C_DIM));
            if ui
                .add_enabled(
                    !busy,
                    egui::DragValue::new(edit.timeout_s)
                        .range(5..=MAX_TIMEOUT_S)
                        .speed(1.0),
                )
                .changed()
            {
                action.config_changed = true;
            }
            ui.end_row();
        });

    if *edit.allow_remote {
        egui::Frame::default()
            .fill(egui::Color32::from_rgb(58, 34, 18))
            .stroke(egui::Stroke::new(1.0_f32, C_WARN))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .corner_radius(egui::CornerRadius::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(
                            "Remote access is ON. Prompts, images and API keys can leave this machine for the endpoint above.",
                        )
                        .strong()
                        .size(12.0)
                        .color(C_WARN),
                    );
                    if ui.button("Turn off remote access").clicked() {
                        *edit.allow_remote = false;
                        action.remote_changed = true;
                        action.config_changed = true;
                    }
                });
            });
    }

    if !models_status.is_empty() {
        ui.label(
            RichText::new(truncate_text(models_status, 180))
                .size(11.5)
                .color(if status_is_error(models_status) {
                    C_WARN
                } else {
                    C_DIM
                }),
        );
    }
    if !test_status.is_empty() {
        ui.label(
            RichText::new(truncate_text(test_status, 200))
                .size(11.5)
                .color(if status_is_error(test_status) {
                    C_WARN
                } else {
                    C_CYAN
                }),
        );
    }
    dim(
        ui,
        "Ollama: http://127.0.0.1:11434 · LM Studio / llama.cpp: http://127.0.0.1:1234/v1. The connection settings are saved with the project. The API key is not saved.",
    );
    egui::CollapsingHeader::new(format!("Recent requests ({})", request_log.len()))
        .id_salt(format!("{id_salt}_log"))
        .show(ui, |ui| {
            if request_log.is_empty() {
                dim(ui, "No requests yet.");
            } else {
                for line in request_log.iter().rev().take(8) {
                    ui.label(RichText::new(line).monospace().size(11.0).color(C_DIM));
                }
                if ui.small_button("Clear log").clicked() {
                    action.clear_log = true;
                }
            }
        });
    action
}

#[cfg(test)]
mod tests {
    use super::status_is_error;

    #[test]
    fn status_helper_recognizes_common_failures() {
        assert!(status_is_error("Could not connect"));
        assert!(status_is_error("TLS handshake failed"));
        assert!(!status_is_error("Connection OK · localhost:1234"));
    }
}
