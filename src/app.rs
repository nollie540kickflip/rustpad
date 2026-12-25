use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use rfd::FileDialog;

use crate::editor::document::{suggested_export_file_name, TabManager, ViewMode};
use crate::editor::encoding::{encode_text, LineEndingKind, TextEncoding};
use crate::editor::search::SearchState;
use crate::editor::table::Delimiter;
use crate::ui::editor_view::show_editor_view;
use crate::ui::large_file_view::show_large_file_view;
use crate::ui::markdown_preview::show_markdown_preview;
use crate::ui::menu_bar::{handle_shortcuts, show_menu_bar, MenuAction, MenuBarState};
use crate::ui::search_bar::{show_search_bar, SearchBarAction};
use crate::ui::status_bar::{show_status_bar, StatusBarAction};
use crate::ui::tab_bar::{
    show_close_confirm_dialog, show_tab_bar, CloseDialogAction, TabAction,
};
use crate::ui::table_view::show_table_view;

const DEFAULT_FONT_SIZE: f32 = 15.0;
const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 32.0;
const STATUS_DURATION: Duration = Duration::from_secs(4);

enum PendingDialogKind {
    OpenFile,
    SaveAs {
        tab_index: usize,
        close_after_save: bool,
    },
    ExportDelimiter {
        tab_index: usize,
        from: Delimiter,
        to: Delimiter,
    },
}

struct PendingFileDialog {
    kind: PendingDialogKind,
    rx: mpsc::Receiver<Option<PathBuf>>,
}

pub struct EditorApp {
    tabs: TabManager,
    search: SearchState,
    font_size: f32,
    dark_mode: bool,
    show_whitespace: bool,
    pending_close_tab: Option<usize>,
    pending_quit: bool,
    allow_close: bool,
    last_window_title: String,
    status_message: Option<(String, Instant)>,
    column_clipboard: Option<String>,
    ime_composing: bool,
    pending_file_dialog: Option<PendingFileDialog>,
}

impl EditorApp {
    pub fn new(loaded_font: Option<&'static str>) -> Self {
        let initial_status = if loaded_font.is_some() {
            Some(("準備完了（日本語フォント読み込み済み）".to_owned(), Instant::now()))
        } else {
            Some((
                "日本語フォントが見つかりませんでした（標準フォントで動作）".to_owned(),
                Instant::now(),
            ))
        };

        Self {
            tabs: TabManager::new(),
            search: SearchState::default(),
            font_size: DEFAULT_FONT_SIZE,
            dark_mode: true,
            show_whitespace: true,
            pending_close_tab: None,
            pending_quit: false,
            allow_close: false,
            last_window_title: String::new(),
            status_message: initial_status,
            column_clipboard: None,
            ime_composing: false,
            pending_file_dialog: None,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    fn current_status(&mut self) -> Option<&str> {
        if let Some((_, created_at)) = &self.status_message {
            if created_at.elapsed() > STATUS_DURATION {
                self.status_message = None;
            }
        }
        self.status_message.as_ref().map(|(s, _)| s.as_str())
    }

    fn refresh_search_if_open(&mut self) {
        if self.search.is_open {
            let content = self.tabs.active_doc().content.clone();
            self.search.refresh_matches(&content);
        }
    }

    fn spawn_file_dialog(
        &mut self,
        ctx: &egui::Context,
        kind: PendingDialogKind,
        run_dialog: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) {
        if self.pending_file_dialog.is_some() {
            self.set_status("ファイルダイアログを開いています...");
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let result = run_dialog();
            let _ = tx.send(result);
            ctx_clone.request_repaint();
        });
        self.pending_file_dialog = Some(PendingFileDialog { kind, rx });
    }

    fn poll_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_file_dialog.as_ref() else {
            return;
        };
        let result = match pending.rx.try_recv() {
            Ok(path_opt) => path_opt,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let Some(pending) = self.pending_file_dialog.take() else {
            return;
        };
        let Some(path) = result else {
            return;
        };

        match pending.kind {
            PendingDialogKind::OpenFile => match self.tabs.open_file(path.clone()) {
                Ok(_) => {
                    self.set_status(format!("開きました: {}", path.display()));
                    self.refresh_search_if_open();
                }
                Err(err) => {
                    self.set_status(format!("ファイルを開けません: {}", err));
                }
            },
            PendingDialogKind::SaveAs {
                tab_index,
                close_after_save,
            } => {
                if tab_index >= self.tabs.tabs.len() {
                    return;
                }
                let encoding = self.tabs.tabs[tab_index].encoding;
                match self.tabs.tabs[tab_index].save_to_path(path) {
                    Ok(outcome) => {
                        if outcome.had_unmappable {
                            self.set_status(format!(
                                "保存しました（警告: {} で表現できない文字が置換されました）: {}",
                                encoding.label(),
                                outcome.path.display()
                            ));
                        } else {
                            self.set_status(format!(
                                "保存しました ({}): {}",
                                encoding.label(),
                                outcome.path.display()
                            ));
                        }
                        if close_after_save {
                            self.tabs.close_tab(tab_index);
                            self.pending_close_tab = None;
                            self.continue_pending_quit(ctx);
                            self.refresh_search_if_open();
                        }
                    }
                    Err(err) => {
                        self.set_status(format!("保存エラー: {}", err));
                    }
                }
            }
            PendingDialogKind::ExportDelimiter {
                tab_index,
                from,
                to,
            } => {
                if tab_index >= self.tabs.tabs.len() {
                    return;
                }
                let doc = &self.tabs.tabs[tab_index];
                let encoding = doc.encoding;
                let converted = doc.export_converted_text(from, to);
                let (bytes, had_unmappable) = encode_text(&converted, encoding);
                match fs::write(&path, bytes) {
                    Ok(()) => {
                        if had_unmappable {
                            self.set_status(format!(
                                "{} に変換して保存しました（警告: {} で表現できない文字が置換されました）: {}",
                                to.format_name(),
                                encoding.label(),
                                path.display()
                            ));
                        } else {
                            self.set_status(format!(
                                "{} に変換して保存しました ({}): {}",
                                to.format_name(),
                                encoding.label(),
                                path.display()
                            ));
                        }
                    }
                    Err(err) => {
                        self.set_status(format!("変換保存エラー: {}", err));
                    }
                }
            }
        }
    }

    fn open_file_dialog(&mut self, ctx: &egui::Context) {
        self.spawn_file_dialog(ctx, PendingDialogKind::OpenFile, || {
            FileDialog::new()
                .add_filter(
                    "コード・テキスト",
                    &[
                        "rs", "toml", "txt", "md", "log", "json", "yaml", "yml", "py", "js", "ts",
                        "html", "css", "c", "cpp", "go", "csv", "tsv",
                    ],
                )
                .add_filter("CSV / TSV", &["csv", "tsv"])
                .add_filter("すべてのファイル", &["*"])
                .pick_file()
        });
    }

    fn save_tab(&mut self, ctx: &egui::Context, index: usize, close_after_save: bool) -> bool {
        if index >= self.tabs.tabs.len() {
            return false;
        }
        let encoding = self.tabs.tabs[index].encoding;
        match self.tabs.tabs[index].save() {
            Ok(Some(outcome)) => {
                if outcome.had_unmappable {
                    self.set_status(format!(
                        "保存しました（警告: {} で表現できない文字が置換されました）: {}",
                        encoding.label(),
                        outcome.path.display()
                    ));
                } else {
                    self.set_status(format!(
                        "保存しました ({}): {}",
                        encoding.label(),
                        outcome.path.display()
                    ));
                }
                true
            }
            Ok(None) => {
                self.save_tab_as(ctx, index, close_after_save);
                false
            }
            Err(err) => {
                self.set_status(format!("保存エラー: {}", err));
                false
            }
        }
    }

    fn save_tab_as(&mut self, ctx: &egui::Context, index: usize, close_after_save: bool) {
        if index >= self.tabs.tabs.len() {
            return;
        }
        let suggested = self.tabs.tabs[index].display_name();
        let parent_dir = self.tabs.tabs[index]
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);
        self.spawn_file_dialog(
            ctx,
            PendingDialogKind::SaveAs {
                tab_index: index,
                close_after_save,
            },
            move || {
                let mut dialog = FileDialog::new().set_file_name(&suggested);
                if let Some(dir) = parent_dir {
                    dialog = dialog.set_directory(dir);
                }
                dialog.save_file()
            },
        );
    }

    fn set_active_encoding(&mut self, encoding: TextEncoding) {
        if self.tabs.active_doc_mut().set_encoding(encoding) {
            self.set_status(format!(
                "文字コードを {} に変更しました（保存時に変換されます）",
                encoding.label()
            ));
        }
    }

    fn reopen_active_with_encoding(&mut self, encoding: TextEncoding) {
        if self.tabs.active_doc().is_dirty() {
            self.set_status(
                "未保存の変更があるため開き直せません（保存または破棄してから実行してください）",
            );
            return;
        }
        match self.tabs.active_doc_mut().reopen_with_encoding(encoding) {
            Ok(Some(true)) => {
                self.refresh_search_if_open();
                self.set_status(format!(
                    "{} で開き直しました（一部デコードできない文字がありました）",
                    encoding.label()
                ));
            }
            Ok(Some(false)) => {
                self.refresh_search_if_open();
                self.set_status(format!("{} で開き直しました", encoding.label()));
            }
            Ok(None) => {
                self.set_status("ファイルが保存されていないため開き直せません");
            }
            Err(err) => {
                self.set_status(format!("開き直しエラー: {}", err));
            }
        }
    }

    fn convert_active_line_ending(&mut self, target: LineEndingKind) {
        let doc = self.tabs.active_doc_mut();
        if doc.view_mode == ViewMode::LargeFile {
            self.set_status("大規模ファイル高速モードは編集できません");
            return;
        }
        if doc.convert_line_ending(target) {
            self.refresh_search_if_open();
            self.set_status(format!("改行コードを {} に変換しました", target.label()));
        }
    }

    fn convert_active_tab(&mut self, from: Delimiter, to: Delimiter) {
        let doc = self.tabs.active_doc_mut();
        if doc.view_mode == ViewMode::LargeFile {
            self.set_status(
                "大規模ファイル高速モードは編集できません（ファイルメニューの変換保存を利用してください）",
            );
            return;
        }
        if doc.convert_delimiter_in_place(from, to) {
            self.refresh_search_if_open();
            self.set_status(format!(
                "{} → {} に変換しました",
                from.format_name(),
                to.format_name()
            ));
        }
    }

    fn export_tab_as_delimiter(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        from: Delimiter,
        to: Delimiter,
    ) {
        if index >= self.tabs.tabs.len() {
            return;
        }
        let doc = &self.tabs.tabs[index];
        let suggested = suggested_export_file_name(doc.path.as_deref(), to);
        let parent_dir = doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);
        let format_name = to.format_name();
        let extension = to.extension();

        self.spawn_file_dialog(
            ctx,
            PendingDialogKind::ExportDelimiter {
                tab_index: index,
                from,
                to,
            },
            move || {
                let mut dialog = FileDialog::new()
                    .set_file_name(&suggested)
                    .add_filter(format_name, &[extension])
                    .add_filter("すべてのファイル", &["*"]);
                if let Some(dir) = parent_dir {
                    dialog = dialog.set_directory(dir);
                }
                dialog.save_file()
            },
        );
    }

    fn request_close_tab(&mut self, index: usize) {
        if index >= self.tabs.tabs.len() {
            return;
        }
        if self.tabs.tabs[index].is_dirty() {
            self.pending_close_tab = Some(index);
        } else {
            self.tabs.close_tab(index);
            self.refresh_search_if_open();
        }
    }

    fn handle_menu_action(&mut self, ctx: &egui::Context, action: MenuAction) {
        match action {
            MenuAction::NewTab => {
                self.tabs.new_tab();
                self.refresh_search_if_open();
            }
            MenuAction::OpenFile => self.open_file_dialog(ctx),
            MenuAction::Save => {
                let idx = self.tabs.active;
                self.save_tab(ctx, idx, false);
            }
            MenuAction::SaveAs => {
                let idx = self.tabs.active;
                self.save_tab_as(ctx, idx, false);
            }
            MenuAction::ExportCsvToTsv => {
                let idx = self.tabs.active;
                self.export_tab_as_delimiter(ctx, idx, Delimiter::Comma, Delimiter::Tab);
            }
            MenuAction::ExportTsvToCsv => {
                let idx = self.tabs.active;
                self.export_tab_as_delimiter(ctx, idx, Delimiter::Tab, Delimiter::Comma);
            }
            MenuAction::SetEncoding(encoding) => {
                self.set_active_encoding(encoding);
            }
            MenuAction::ReopenWithEncoding(encoding) => {
                self.reopen_active_with_encoding(encoding);
            }
            MenuAction::CloseActiveTab => {
                let idx = self.tabs.active;
                self.request_close_tab(idx);
            }
            MenuAction::Quit => {
                if self.tabs.has_any_dirty() {
                    self.pending_quit = true;
                    if let Some(dirty_idx) = self.tabs.tabs.iter().position(|d| d.is_dirty()) {
                        self.pending_close_tab = Some(dirty_idx);
                    }
                } else {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            MenuAction::Find => {
                self.search.open_find();
                self.refresh_search_if_open();
            }
            MenuAction::Replace => {
                self.search.open_replace();
                self.refresh_search_if_open();
            }
            MenuAction::ConvertCsvToTsv => {
                self.convert_active_tab(Delimiter::Comma, Delimiter::Tab);
            }
            MenuAction::ConvertTsvToCsv => {
                self.convert_active_tab(Delimiter::Tab, Delimiter::Comma);
            }
            MenuAction::ConvertLineEnding(target) => {
                self.convert_active_line_ending(target);
            }
            MenuAction::ZoomIn => {
                self.font_size = (self.font_size + 1.0).min(MAX_FONT_SIZE);
            }
            MenuAction::ZoomOut => {
                self.font_size = (self.font_size - 1.0).max(MIN_FONT_SIZE);
            }
            MenuAction::ZoomReset => {
                self.font_size = DEFAULT_FONT_SIZE;
            }
            MenuAction::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
            }
            MenuAction::ToggleViewMode => {
                self.tabs.active_doc_mut().toggle_view_mode();
            }
            MenuAction::ToggleTableHeader => {
                let doc = self.tabs.active_doc_mut();
                doc.table_has_header = !doc.table_has_header;
            }
            MenuAction::ToggleMarkdownPreview => {
                let doc = self.tabs.active_doc_mut();
                doc.toggle_markdown_preview();
            }
            MenuAction::ToggleWhitespace => {
                self.show_whitespace = !self.show_whitespace;
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                match self.tabs.open_file(path.clone()) {
                    Ok(_) => {
                        self.set_status(format!("開きました: {}", path.display()));
                        self.refresh_search_if_open();
                    }
                    Err(err) => {
                        self.set_status(format!("ファイルを開けません: {}", err));
                    }
                }
            }
        }
    }

    fn update_window_title(&mut self, ctx: &egui::Context) {
        let doc = self.tabs.active_doc();
        let dirty_mark = if doc.is_dirty() { "● " } else { "" };
        let title = format!("{}{} - Rustpad", dirty_mark, doc.display_name());
        if title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_window_title = title;
        }
    }

    fn handle_close_confirmation(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.tabs.has_any_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_quit = true;
            if let Some(dirty_idx) = self.tabs.tabs.iter().position(|d| d.is_dirty()) {
                self.pending_close_tab = Some(dirty_idx);
            }
        }

        if let Some(idx) = self.pending_close_tab {
            if idx >= self.tabs.tabs.len() {
                self.pending_close_tab = None;
                return;
            }
            let doc_name = self.tabs.tabs[idx].display_name();
            if let Some(choice) = show_close_confirm_dialog(ctx, &doc_name) {
                match choice {
                    CloseDialogAction::SaveAndClose => {
                        if self.save_tab(ctx, idx, true) {
                            self.tabs.close_tab(idx);
                            self.pending_close_tab = None;
                            self.continue_pending_quit(ctx);
                        }
                    }
                    CloseDialogAction::DiscardAndClose => {
                        self.tabs.close_tab(idx);
                        self.pending_close_tab = None;
                        self.continue_pending_quit(ctx);
                    }
                    CloseDialogAction::Cancel => {
                        self.pending_close_tab = None;
                        self.pending_quit = false;
                    }
                }
                self.refresh_search_if_open();
            }
        }
    }

    fn continue_pending_quit(&mut self, ctx: &egui::Context) {
        if !self.pending_quit {
            return;
        }
        if let Some(next_dirty) = self.tabs.tabs.iter().position(|d| d.is_dirty()) {
            self.pending_close_tab = Some(next_dirty);
        } else {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for EditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.dark_mode {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }

        ctx.input_mut(|input| {
            let events = std::mem::take(&mut input.events);
            input.events = normalize_ime_events(events, &mut self.ime_composing);
        });

        self.poll_file_dialog(ctx);
        self.handle_dropped_files(ctx);
        self.handle_close_confirmation(ctx);

        if let Some(action) = handle_shortcuts(ctx) {
            self.handle_menu_action(ctx, action);
        }

        let menu_state = {
            let doc = self.tabs.active_doc();
            MenuBarState {
                dark_mode: self.dark_mode,
                view_mode: doc.view_mode,
                table_has_header: doc.table_has_header,
                markdown_preview: doc.markdown_preview,
                show_whitespace: self.show_whitespace,
                encoding: doc.encoding,
                line_ending: doc.line_ending,
                line_ending_mixed: doc.line_ending_mixed,
                has_file_path: doc.path.is_some(),
            }
        };
        if let Some(action) = show_menu_bar(ctx, menu_state) {
            self.handle_menu_action(ctx, action);
        }

        if let Some(tab_action) = show_tab_bar(ctx, &self.tabs.tabs, self.tabs.active) {
            match tab_action {
                TabAction::Select(idx) => {
                    if idx < self.tabs.tabs.len() {
                        self.tabs.active_doc_mut().rect_dragging = false;
                        self.tabs.active = idx;
                        self.refresh_search_if_open();
                    }
                }
                TabAction::Close(idx) => self.request_close_tab(idx),
                TabAction::NewTab => {
                    self.tabs.new_tab();
                    self.refresh_search_if_open();
                }
            }
        }

        let search_actions = show_search_bar(ctx, &mut self.search);
        for action in search_actions {
            match action {
                SearchBarAction::QueryChanged => {
                    self.refresh_search_if_open();
                    if !self.search.matches.is_empty() {
                        self.search.jump_to_match_requested = true;
                    }
                }
                SearchBarAction::Next => {
                    self.search.next_match();
                }
                SearchBarAction::Prev => {
                    self.search.prev_match();
                }
                SearchBarAction::ReplaceOne => {
                    let doc = self.tabs.active_doc_mut();
                    if doc.view_mode == ViewMode::LargeFile {
                        self.set_status("大規模ファイル高速モードは読み取り専用です");
                    } else if self.search.replace_current(&mut doc.content) {
                        doc.invalidate_content_caches();
                        doc.clear_rect_selection();
                        doc.clear_column_selection();
                        self.set_status("1 件置換しました");
                    }
                }
                SearchBarAction::ReplaceAll => {
                    let doc = self.tabs.active_doc_mut();
                    if doc.view_mode == ViewMode::LargeFile {
                        self.set_status("大規模ファイル高速モードは読み取り専用です");
                    } else {
                        let count = self.search.replace_all(&mut doc.content);
                        if count > 0 {
                            doc.invalidate_content_caches();
                            doc.clear_rect_selection();
                            doc.clear_column_selection();
                        }
                        self.set_status(format!("{} 件すべて置換しました", count));
                    }
                }
                SearchBarAction::Close => {
                    self.search.close();
                }
            }
        }

        let status_text = self.current_status().map(ToOwned::to_owned);
        if let Some(status_action) = show_status_bar(
            ctx,
            self.tabs.active_doc(),
            self.font_size,
            status_text.as_deref(),
            self.dark_mode,
            self.show_whitespace,
        ) {
            match status_action {
                StatusBarAction::ToggleTheme => {
                    self.dark_mode = !self.dark_mode;
                }
                StatusBarAction::ToggleViewMode => {
                    self.tabs.active_doc_mut().toggle_view_mode();
                }
                StatusBarAction::ToggleMarkdownPreview => {
                    self.tabs.active_doc_mut().toggle_markdown_preview();
                }
                StatusBarAction::ToggleWhitespace => {
                    self.show_whitespace = !self.show_whitespace;
                }
                StatusBarAction::SetEncoding(encoding) => {
                    self.set_active_encoding(encoding);
                }
                StatusBarAction::ReopenWithEncoding(encoding) => {
                    self.reopen_active_with_encoding(encoding);
                }
                StatusBarAction::ConvertLineEnding(target) => {
                    self.convert_active_line_ending(target);
                }
            }
        }

        {
            let doc = self.tabs.active_doc_mut();
            if doc.view_mode == ViewMode::Text && doc.markdown_preview {
                show_markdown_preview(ctx, doc, self.font_size, self.dark_mode);
            }
        }

        let mut view_status_msg: Option<String> = None;
        let mut pending_export: Option<(Delimiter, Delimiter)> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(0.0))
            .show(ctx, |ui| {
                let doc = self.tabs.active_doc_mut();
                let changed = match doc.view_mode {
                    ViewMode::Text => {
                        let text_changed = show_editor_view(
                            ui,
                            doc,
                            &mut self.search,
                            self.font_size,
                            self.dark_mode,
                            self.show_whitespace,
                        );
                        if text_changed {
                            doc.invalidate_content_caches();
                        }
                        text_changed
                    }
                    ViewMode::Table => {
                        let outcome = show_table_view(
                            ui,
                            doc,
                            &mut self.search,
                            &mut self.column_clipboard,
                            self.font_size,
                            self.dark_mode,
                        );
                        view_status_msg = outcome.status_message;
                        pending_export = outcome.export_request;
                        outcome.changed
                    }
                    ViewMode::LargeFile => {
                        view_status_msg = show_large_file_view(
                            ui,
                            doc,
                            &mut self.search,
                            self.font_size,
                            self.dark_mode,
                        );
                        false
                    }
                };
                if changed && self.search.is_open {
                    let content = doc.content.clone();
                    self.search.refresh_matches(&content);
                }
            });
        if let Some(msg) = view_status_msg {
            self.set_status(msg);
        }
        if let Some((from, to)) = pending_export {
            let idx = self.tabs.active;
            self.export_tab_as_delimiter(ctx, idx, from, to);
        }

        self.update_window_title(ctx);
    }
}

/// Converts standalone `ImeEvent::Commit` events (sent without an active preedit, such as
/// fullwidth space `\u{3000}` or direct IME punctuation) into `Event::Text` so `egui 0.31`'s
/// `TextEdit` does not drop them due to a stale `ime_cursor_range`.
fn normalize_ime_events(events: Vec<egui::Event>, ime_composing: &mut bool) -> Vec<egui::Event> {
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        match event {
            egui::Event::Ime(egui::ImeEvent::Preedit(ref text)) => {
                *ime_composing = !text.is_empty();
                out.push(event);
            }
            egui::Event::Ime(egui::ImeEvent::Disabled) => {
                *ime_composing = false;
                out.push(event);
            }
            egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                if *ime_composing {
                    *ime_composing = false;
                    out.push(egui::Event::Ime(egui::ImeEvent::Commit(text)));
                } else if !text.is_empty() {
                    out.push(egui::Event::Text(text));
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_ime_events_should_convert_standalone_fullwidth_space_commit_to_text() {
        let mut composing = false;
        let events = vec![egui::Event::Ime(egui::ImeEvent::Commit("\u{3000}".to_owned()))];
        let normalized = normalize_ime_events(events, &mut composing);

        assert!(!composing);
        assert_eq!(normalized, vec![egui::Event::Text("\u{3000}".to_owned())]);
    }

    #[test]
    fn normalize_ime_events_should_preserve_preedit_commit_sequence() {
        let mut composing = false;
        let frame1 = normalize_ime_events(
            vec![egui::Event::Ime(egui::ImeEvent::Preedit("にほんご".to_owned()))],
            &mut composing,
        );
        assert!(composing);
        assert_eq!(
            frame1,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit("にほんご".to_owned()))]
        );

        let frame2 = normalize_ime_events(
            vec![egui::Event::Ime(egui::ImeEvent::Commit("日本語".to_owned()))],
            &mut composing,
        );
        assert!(!composing);
        assert_eq!(
            frame2,
            vec![egui::Event::Ime(egui::ImeEvent::Commit("日本語".to_owned()))]
        );

        // Next standalone fullwidth space after commit is converted to Event::Text
        let frame3 = normalize_ime_events(
            vec![egui::Event::Ime(egui::ImeEvent::Commit("\u{3000}".to_owned()))],
            &mut composing,
        );
        assert_eq!(frame3, vec![egui::Event::Text("\u{3000}".to_owned())]);
    }
}
