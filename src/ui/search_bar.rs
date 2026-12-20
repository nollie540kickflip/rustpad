use eframe::egui;

use crate::editor::search::SearchState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchBarAction {
    QueryChanged,
    Next,
    Prev,
    ReplaceOne,
    ReplaceAll,
    Close,
}

pub fn show_search_bar(ctx: &egui::Context, search: &mut SearchState) -> Vec<SearchBarAction> {
    let mut actions = Vec::new();
    if !search.is_open {
        return actions;
    }

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        actions.push(SearchBarAction::Close);
        return actions;
    }

    egui::TopBottomPanel::top("search_bar").show(ctx, |ui| {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let toggle_text = if search.show_replace { "▼" } else { "▶" };
            if ui
                .button(toggle_text)
                .on_hover_text("置換パネルを切替")
                .clicked()
            {
                search.show_replace = !search.show_replace;
            }

            ui.label("検索:");
            let query_resp = ui.add(
                egui::TextEdit::singleline(&mut search.query)
                    .desired_width(220.0)
                    .hint_text("検索文字列..."),
            );

            if search.focus_query_requested {
                query_resp.request_focus();
                search.focus_query_requested = false;
            }

            if query_resp.changed() {
                actions.push(SearchBarAction::QueryChanged);
            }

            if query_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if ui.input(|i| i.modifiers.shift) {
                    actions.push(SearchBarAction::Prev);
                } else {
                    actions.push(SearchBarAction::Next);
                }
                query_resp.request_focus();
            }

            if ui
                .selectable_label(search.case_sensitive, "Aa")
                .on_hover_text("大文字・小文字を区別")
                .clicked()
            {
                search.case_sensitive = !search.case_sensitive;
                actions.push(SearchBarAction::QueryChanged);
            }

            let count_text = if search.query.is_empty() {
                String::new()
            } else if let Some(curr) = search.current {
                format!("{} / {}", curr + 1, search.matches.len())
            } else {
                "0 件".to_owned()
            };
            ui.label(count_text);

            if ui.button("前へ").on_hover_text("Shift+Enter").clicked() {
                actions.push(SearchBarAction::Prev);
            }
            if ui.button("次へ").on_hover_text("Enter").clicked() {
                actions.push(SearchBarAction::Next);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("閉じる (Esc)").clicked() {
                    actions.push(SearchBarAction::Close);
                }
            });
        });

        if search.show_replace {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_space(28.0);
                ui.label("置換:");
                ui.add(
                    egui::TextEdit::singleline(&mut search.replace_with)
                        .desired_width(220.0)
                        .hint_text("置換後の文字列..."),
                );

                if ui.button("置換").clicked() {
                    actions.push(SearchBarAction::ReplaceOne);
                }
                if ui.button("すべて置換").clicked() {
                    actions.push(SearchBarAction::ReplaceAll);
                }
            });
        }
        ui.add_space(2.0);
    });

    actions
}
