use eframe::egui;

use crate::editor::document::ViewMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    NewTab,
    OpenFile,
    Save,
    SaveAs,
    ExportCsvToTsv,
    ExportTsvToCsv,
    CloseActiveTab,
    Quit,
    Find,
    Replace,
    ConvertCsvToTsv,
    ConvertTsvToCsv,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleTheme,
    ToggleViewMode,
    ToggleTableHeader,
    ToggleMarkdownPreview,
    ToggleWhitespace,
}

pub fn handle_shortcuts(ctx: &egui::Context) -> Option<MenuAction> {
    ctx.input_mut(|i| {
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        )) {
            return Some(MenuAction::SaveAs);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::S,
        )) {
            return Some(MenuAction::Save);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::O,
        )) {
            return Some(MenuAction::OpenFile);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::N,
        )) {
            return Some(MenuAction::NewTab);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::W,
        )) {
            return Some(MenuAction::ToggleWhitespace);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::W,
        )) {
            return Some(MenuAction::CloseActiveTab);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::F,
        )) {
            return Some(MenuAction::Find);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::H,
        )) {
            return Some(MenuAction::Replace);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Plus,
        )) || i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Equals,
        )) {
            return Some(MenuAction::ZoomIn);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Minus,
        )) {
            return Some(MenuAction::ZoomOut);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Num0,
        )) {
            return Some(MenuAction::ZoomReset);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::E,
        )) {
            return Some(MenuAction::ToggleViewMode);
        }
        if i.consume_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::M,
        )) {
            return Some(MenuAction::ToggleMarkdownPreview);
        }
        None
    })
}

pub fn show_menu_bar(
    ctx: &egui::Context,
    dark_mode: bool,
    view_mode: ViewMode,
    table_has_header: bool,
    markdown_preview: bool,
    show_whitespace: bool,
) -> Option<MenuAction> {
    let mut action = None;

    egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("ファイル", |ui| {
                if ui.button("新規作成 (Ctrl+N)").clicked() {
                    action = Some(MenuAction::NewTab);
                    ui.close_menu();
                }
                if ui.button("開く... (Ctrl+O)").clicked() {
                    action = Some(MenuAction::OpenFile);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("上書き保存 (Ctrl+S)").clicked() {
                    action = Some(MenuAction::Save);
                    ui.close_menu();
                }
                if ui.button("名前を付けて保存... (Ctrl+Shift+S)").clicked() {
                    action = Some(MenuAction::SaveAs);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("CSV → TSV として保存...").clicked() {
                    action = Some(MenuAction::ExportCsvToTsv);
                    ui.close_menu();
                }
                if ui.button("TSV → CSV として保存...").clicked() {
                    action = Some(MenuAction::ExportTsvToCsv);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("タブを閉じる (Ctrl+W)").clicked() {
                    action = Some(MenuAction::CloseActiveTab);
                    ui.close_menu();
                }
                if ui.button("終了").clicked() {
                    action = Some(MenuAction::Quit);
                    ui.close_menu();
                }
            });

            ui.menu_button("編集", |ui| {
                if ui.button("検索 (Ctrl+F)").clicked() {
                    action = Some(MenuAction::Find);
                    ui.close_menu();
                }
                if ui.button("置換 (Ctrl+H)").clicked() {
                    action = Some(MenuAction::Replace);
                    ui.close_menu();
                }
                ui.separator();
                let editable = view_mode != ViewMode::LargeFile;
                if ui
                    .add_enabled(editable, egui::Button::new("CSV → TSV に変換（現在のタブ）"))
                    .clicked()
                {
                    action = Some(MenuAction::ConvertCsvToTsv);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(editable, egui::Button::new("TSV → CSV に変換（現在のタブ）"))
                    .clicked()
                {
                    action = Some(MenuAction::ConvertTsvToCsv);
                    ui.close_menu();
                }
            });

            ui.menu_button("表示", |ui| {
                if ui.button("文字を大きく (Ctrl++)").clicked() {
                    action = Some(MenuAction::ZoomIn);
                    ui.close_menu();
                }
                if ui.button("文字を小さく (Ctrl+-)").clicked() {
                    action = Some(MenuAction::ZoomOut);
                    ui.close_menu();
                }
                if ui.button("文字サイズをリセット (Ctrl+0)").clicked() {
                    action = Some(MenuAction::ZoomReset);
                    ui.close_menu();
                }
                ui.separator();
                let theme_label = if dark_mode {
                    "ライトテーマへ切替"
                } else {
                    "ダークテーマへ切替"
                };
                if ui.button(theme_label).clicked() {
                    action = Some(MenuAction::ToggleTheme);
                    ui.close_menu();
                }
                ui.separator();
                let view_label = match view_mode {
                    ViewMode::Text => "列表示（テーブル）へ切替 (Ctrl+Shift+E)",
                    ViewMode::Table | ViewMode::LargeFile => "テキスト表示へ切替 (Ctrl+Shift+E)",
                };
                if ui.button(view_label).clicked() {
                    action = Some(MenuAction::ToggleViewMode);
                    ui.close_menu();
                }
                let header_label = if table_has_header {
                    "✓ 1行目をヘッダーとして扱う"
                } else {
                    "   1行目をヘッダーとして扱う"
                };
                if ui.button(header_label).clicked() {
                    action = Some(MenuAction::ToggleTableHeader);
                    ui.close_menu();
                }
                let md_label = if markdown_preview {
                    "✓ Markdown プレビュー (Ctrl+Shift+M)"
                } else {
                    "   Markdown プレビュー (Ctrl+Shift+M)"
                };
                if ui.button(md_label).clicked() {
                    action = Some(MenuAction::ToggleMarkdownPreview);
                    ui.close_menu();
                }
                let ws_label = if show_whitespace {
                    "✓ 特殊文字を表示 (Ctrl+Shift+W)"
                } else {
                    "   特殊文字を表示 (Ctrl+Shift+W)"
                };
                if ui.button(ws_label).clicked() {
                    action = Some(MenuAction::ToggleWhitespace);
                    ui.close_menu();
                }
            });
        });
    });

    action
}
