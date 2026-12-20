use eframe::egui;

use crate::editor::document::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Select(usize),
    Close(usize),
    NewTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDialogAction {
    SaveAndClose,
    DiscardAndClose,
    Cancel,
}

pub fn show_tab_bar(
    ctx: &egui::Context,
    tabs: &[Document],
    active: usize,
) -> Option<TabAction> {
    let mut action = None;

    egui::TopBottomPanel::top("tab_bar").show(ctx, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("tab_bar_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    for (idx, doc) in tabs.iter().enumerate() {
                        let is_active = idx == active;
                        let title = if doc.is_dirty() {
                            format!("● {}", doc.display_name())
                        } else {
                            doc.display_name()
                        };

                        let fill = if is_active {
                            ui.visuals().selection.bg_fill.gamma_multiply(0.35)
                        } else {
                            ui.visuals().faint_bg_color
                        };

                        egui::Frame::NONE
                            .fill(fill)
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let label_btn = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(title).strong().size(13.0),
                                        )
                                        .frame(false),
                                    );
                                    if label_btn.clicked() {
                                        action = Some(TabAction::Select(idx));
                                    }

                                    let close_btn = ui
                                        .add(
                                            egui::Button::new(egui::RichText::new("×").size(13.0))
                                                .frame(false),
                                        )
                                        .on_hover_text("タブを閉じる");
                                    if close_btn.clicked() {
                                        action = Some(TabAction::Close(idx));
                                    }
                                });
                            });
                    }

                    if ui
                        .button(egui::RichText::new(" + ").strong())
                        .on_hover_text("新しいタブ (Ctrl+N)")
                        .clicked()
                    {
                        action = Some(TabAction::NewTab);
                    }
                });
            });
    });

    action
}

pub fn show_close_confirm_dialog(
    ctx: &egui::Context,
    doc_name: &str,
) -> Option<CloseDialogAction> {
    let mut action = None;

    egui::Window::new("未保存の変更")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!(
                "「{}」には未保存の変更があります。閉じる前に保存しますか？",
                doc_name
            ));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("保存して閉じる").clicked() {
                    action = Some(CloseDialogAction::SaveAndClose);
                }
                if ui.button("保存せず閉じる").clicked() {
                    action = Some(CloseDialogAction::DiscardAndClose);
                }
                if ui.button("キャンセル").clicked() {
                    action = Some(CloseDialogAction::Cancel);
                }
            });
        });

    action
}
