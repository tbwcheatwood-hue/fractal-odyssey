//! Custom WGSL formula editor: a floating window with naga validation,
//! structured inline diagnostics and explicit Apply/Clear actions.

use crate::app::*;
use crate::ui::*;
use crate::worlds::{self, CustomFormulaError};
use eframe::egui;
use egui::{Align2, Id, RichText};

#[derive(Clone)]
struct CustomEditorState {
    open: bool,
    name: String,
    source: String,
    errors: Vec<CustomFormulaError>,
    validated: bool,
    message: String,
}

const DEFAULT_SNIPPET: &str = "fn custom_de(p: vec3<f32>) -> Field {\n    // Example: a soft sphere of radius 1. Swap in your own distance estimator.\n    let q = domain(p);\n    let r = length(q);\n    let d = (r - 1.0) * 0.5;\n    return Field(max(d, 0.0), r, 0.0, 1.0, 0.0);\n}\n";

fn editor_id() -> Id {
    Id::new("fo_custom_formula_editor")
}

/// The stored custom formula is the wrapped WGSL module. Recover the user's
/// snippet for re-editing when the standard template marker is present.
fn snippet_from_wrapped(wrapped: &str) -> Option<String> {
    wrapped
        .split_once("\n\n// ---- standard FRACTAL ODYSSEY custom formula template ----")
        .map(|(snippet, _)| snippet.to_string())
}

impl FractalOdysseyApp {
    /// Open (or focus) the custom WGSL editor with the current custom formula
    /// loaded, or an example template when none is installed.
    pub(crate) fn open_custom_formula_editor(&mut self, ctx: &egui::Context) {
        let existing = ctx.data(|d| d.get_temp::<CustomEditorState>(editor_id()));
        let st = match existing {
            Some(mut s) => {
                s.open = true;
                s
            }
            None => CustomEditorState {
                open: true,
                name: self
                    .custom_formula
                    .as_ref()
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| "My custom formula".into()),
                source: self
                    .custom_formula
                    .as_ref()
                    .map(|c| snippet_from_wrapped(&c.source).unwrap_or_else(|| c.source.clone()))
                    .unwrap_or_else(|| DEFAULT_SNIPPET.to_string()),
                errors: Vec::new(),
                validated: false,
                message: String::new(),
            },
        };
        ctx.data_mut(|d| d.insert_temp(editor_id(), st));
    }

    pub(crate) fn custom_formula_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = ctx.data(|d| d.get_temp::<CustomEditorState>(editor_id())) else {
            return;
        };
        if !st.open {
            return;
        }
        let mut do_validate = false;
        let mut do_apply = false;
        let mut do_clear = false;
        let mut do_close = false;
        let has_formula = self.custom_formula.is_some();

        egui::Window::new(RichText::new("Custom WGSL Formula").family(display_font()).color(C_GOLD))
            .id(Id::new("custom_formula_window"))
            .open(&mut st.open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 620.0])
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("custom_formula_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "Write a WGSL distance estimator. The app wraps it in the standard FRACTAL ODYSSEY 3D template and checks it with naga before it is installed. A broken snippet never replaces the active pipeline.",
                        )
                        .size(12.5)
                        .color(C_TEXT),
                    );
                    ui.add_space(3.0);
                    dim(ui, "Required ABI:  fn custom_de(p: vec3<f32>) -> Field   (Field(d, trap, trap2, iter, aux)).  Optional:  fn custom_color(p: vec3<f32>, f: Field) -> vec3<f32>. Helpers such as domain(p) and Field are provided by the template.");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name").size(12.5).color(C_DIM));
                        ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(300.0).hint_text("My custom formula"));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Snippet").size(12.5).color(C_DIM));
                    ui.add(
                        egui::TextEdit::multiline(&mut st.source)
                            .code_editor()
                            .desired_rows(16)
                            .desired_width(f32::INFINITY)
                            .hint_text("fn custom_de(p: vec3<f32>) -> Field { ... }"),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Validate").clicked() {
                            do_validate = true;
                        }
                        let can_apply = st.validated && st.errors.is_empty() && !st.source.trim().is_empty();
                        if ui.add_enabled(can_apply, egui::Button::new(RichText::new("Apply formula").strong().color(C_BG)).fill(C_CYAN)).on_hover_text("Validate first, then install this formula on the live pipeline.").clicked() {
                            do_apply = true;
                        }
                        if ui.add_enabled(has_formula, egui::Button::new("Clear custom formula")).clicked() {
                            do_clear = true;
                        }
                        if ui.button("Close").clicked() {
                            do_close = true;
                        }
                    });
                    if st.validated {
                        if st.errors.is_empty() {
                            ui.label(RichText::new("✓ Validation passed. Press Apply formula to install it.").size(12.5).color(C_CYAN));
                        } else {
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("✗ Validation failed with {} error(s):", st.errors.len())).size(12.5).color(C_DANGER));
                            for err in &st.errors {
                                ui.label(
                                    RichText::new(format!("line {}, column {}: {}", err.line, err.column, err.message))
                                        .monospace()
                                        .size(11.5)
                                        .color(C_DANGER),
                                );
                            }
                        }
                    }
                    if !st.message.is_empty() {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&st.message).size(12.0).color(C_DIM));
                    }
                    ui.add_space(4.0);
                    if let Some(cf) = &self.custom_formula {
                        dim(ui, &format!("Active custom formula: {} (revision {}, wrapped source {} bytes). It is saved with scene documents and PNG exports.", cf.name, cf.revision, cf.source.len()));
                    } else {
                        dim(ui, "No custom formula is installed; built-in formulas are active.");
                    }
                });
            });

        if do_validate || do_apply {
            if st.source.trim().is_empty() {
                st.errors = vec![CustomFormulaError {
                    line: 1,
                    column: 1,
                    message: "The snippet is empty.".into(),
                }];
                st.validated = true;
                st.message = "Nothing to validate.".into();
            } else {
                match worlds::validate_custom_formula(&st.name, &st.source) {
                    Ok(v) => {
                        st.errors.clear();
                        st.validated = true;
                        st.message = format!("Valid WGSL. Wrapped source hash {:016x}.", v.hash);
                        if do_apply {
                            self.dispatch(
                                ctx,
                                AppCommand::SetCustomFormula {
                                    name: v.name.clone(),
                                    source: v.wrapped_source.clone(),
                                },
                            );
                            self.dispatch(
                                ctx,
                                AppCommand::SetFormula(crate::model::FormulaId::Mandelbulb),
                            );
                            self.toast(
                                "Custom WGSL formula applied. Built-in formula saved in history.",
                            );
                            st.message = "Applied to the live renderer.".into();
                            st.open = false;
                        }
                    }
                    Err(errs) => {
                        st.errors = errs;
                        st.validated = true;
                        st.message = "Fix the listed errors, then validate again.".into();
                    }
                }
            }
        }
        if do_clear {
            self.dispatch(ctx, AppCommand::ClearCustomFormula);
            st.errors.clear();
            st.validated = false;
            st.message = "Custom formula cleared.".into();
            self.toast("Custom WGSL formula cleared.");
        }
        if do_close {
            st.open = false;
        }
        ctx.data_mut(|d| d.insert_temp(editor_id(), st));
    }
}
