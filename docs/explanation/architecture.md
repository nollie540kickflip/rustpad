# アーキテクチャと設計思想

このドキュメントでは、`rustpad` の内部構造と主要な設計判断の背景を解説します。コードベースを読み解いたり、新機能を追加したりする際の指針として利用してください。

## 1. モジュール構成と責務分離

`rustpad` は **状態管理（`app`）**、**ドメインロジック（`editor`）**、**描画（`ui`）**、**環境依存処理（`platform`）** の 4 層に分離されています。

```mermaid
flowchart TD
    Main["src/main.rs\n(eframe 起動・ネイティブ設定)"] --> Platform["src/platform/\nfonts.rs (日本語フォント検出)"]
    Main --> App["src/app.rs\n(EditorApp: フレーム更新・アクション調停)"]

    App --> UI["src/ui/\nmenu_bar / tab_bar / search_bar\neditor_view / table_view / status_bar"]
    App --> Editor["src/editor/\ndocument / search / highlight\ntable / rect_selection"]

    UI --> Editor
```

| レイヤー | 主なモジュール | 責務 |
| :--- | :--- | :--- |
| **エントリポイント** | `src/main.rs` | ウィンドウサイズ・D&D 設定・日本語フォント初期化・`eframe::run_native` 起動 |
| **アプリケーション** | `src/app.rs` | `EditorApp` による 1 フレームの更新フロー調停、ダイアログ制御、未保存確認 |
| **ドメインロジック** | `src/editor/` | ドキュメント・タブ管理、検索・置換、シンタックスハイライト、CSV/TSV パース、矩形選択演算 |
| **UI 描画** | `src/ui/` | `egui` ウィジェットの描画とユーザー操作のアクション enum 返却 |
| **プラットフォーム** | `src/platform/` | OS ごとの日本語フォント探索と `egui::FontDefinitions` 登録 |

UI モジュールは可能な限り「状態を受け取り、`MenuAction` / `TabAction` / `SearchBarAction` / `StatusBarAction` といった小さなアクション enum を返す」構造にしており、アプリ全体の状態遷移を `EditorApp::update()` に集約しています。

---

## 2. `Document.content` を単一正本（Single Source of Truth）とする設計

`Document` は、テキスト表示と列表示（CSV / TSV）という 2 つのビューを持ちますが、**ドキュメントの正本は常に `Document.content: String` のみ**としています。

この設計により以下の利点を得ています。

- **未保存判定の単純化**: `is_dirty()` は常に `self.content != self.saved_content` の単純比較で完結します。
- **保存・検索・置換の共通化**: ファイル保存（`save` / `save_to_path`）や `SearchState` による検索・置換は、現在の表示モードを意識せず `doc.content` に対して統一的に動作します。
- **閲覧のみの非破壊性**: `.csv` / `.tsv` を開いてテーブルビューで閲覧するだけでは `content` を書き換えないため、クォート有無などの細かなフォーマット差で誤って「未保存」扱いになることがありません。

---

## 3. IMGUI におけるテーブルキャッシュと仮想スクロール

`egui` はイミディエイトモード GUI（IMGUI）であり、操作中やアニメーション中は毎秒数十回 `update()` が呼ばれます。毎フレーム `doc.content` から CSV / TSV を再パースすると大規模ファイルでフレームレートが低下します。

そのため、以下の 2 段構えで性能を担保しています。

1. **遅延パース＆無効化キャッシュ（`Document.table_cache: Option<TableData>`）**
   - 列表示が必要になったタイミングで 1 度だけ `TableData::parse()` を実行してキャッシュします。
   - テキスト編集・検索置換・区切り文字変更時に `invalidate_table_cache()` でキャッシュを破棄し、整合性を保ちます。
   - テーブル上でセルや行・列を編集したときのみ `TableData` を直接更新し、`sync_content_from_table()` で正本 `content` へ再シリアライズします。
2. **仮想スクロール（`egui_extras::TableBuilder::body().rows()`）**
   - 画面内に見えている行のみを `TextEdit` として構築・描画するため、行数が増えても 1 フレームあたりの描画コストは一定に抑えられます。

---

## 4. `egui::TextEdit` に対するイベント横取りによる矩形選択

`egui::TextEdit` は標準では線形選択（1 つの開始〜終了範囲）しかサポートせず、`.show(ui)` の内部でキーボード・クリップボードイベントを消費します。

`rustpad` では `TextEdit` をフォーク・再実装せず、次の 3 段階で矩形選択を統合しています。

1. **事前イベント横取り（`handle_rect_keyboard_events`）**:
   - `TextEdit::show(ui)` を呼ぶ**前**に `ctx.input_mut` からイベントを検査し、`Alt + Shift + 矢印キー` および矩形選択中の編集・コピー・カット・ペーストイベントを消費して `editor::rect_selection` で処理します。
2. **レイアウト結果を用いた座標変換（`output.galley`）**:
   - 等幅フォント＋折り返しなし（`wrap.max_width = f32::INFINITY`）の構成により、`output.galley.rows` と論理行が 1 対 1 で対応します。
   - `Alt + ドラッグ` 時は `galley.cursor_from_pos` で文字位置へ変換し、行末より右側の領域は等幅基準幅から仮想列を外挿します。また `TextEdit` 側の線形選択を単一カーソルへ折りたたむことで、通常選択ハイライトとの競合を防ぎます。
3. **オーバーレイ描画（`paint_rect_selection`）**:
   - `galley.pos_from_cursor` から各行の正確な描画座標を求め、`ui.painter()` に半透明の矩形ハイライトと全選択行の 2px 縦キャレットを描画します。

---

## 5. UTF-8 安全性とテスト方針

日本語を含むマルチバイト文字を安全に扱うため、エディタのカーソル・検索・矩形選択ロジックはバイト境界での直接スライスを避け、`chars()` / `char_indices()` ベースで文字境界を算出しています。

また、GUI フレームワーク（`egui`）に依存する描画コードと、純粋な文字列・データ変換ロジック（`editor::document`, `editor::search`, `editor::highlight`, `editor::table`, `editor::rect_selection`）を明確に分離することで、ディスプレイ環境のない CI や開発端末でも `cargo test` によってコア仕様を高速に回帰検証できる構造を維持しています。
