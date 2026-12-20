# Rustpad

Rust と `eframe` / `egui` で構築された、軽量なマルチタブ GUI コードエディタです。シンタックスハイライト、検索・置換、CSV / TSV の表形式列表示＆直接編集、矩形選択による複数行同時編集に対応しています。

## 主な機能

- **マルチタブ編集**: 複数ファイルをタブで切り替え、未保存変更の確認ダイアログと `●` マーカーで編集状態を管理
- **シンタックスハイライト**: `syntect` による 20 種類以上の言語・形式のハイライト表示と行番号ガター
- **検索・置換**: 大文字・小文字の区別切替、一致箇所のハイライト＆ジャンプ、1 件置換・全置換
- **CSV / TSV 列表示（テーブルビュー）**: `.csv` / `.tsv` ファイルの自動列表示、1 行目ヘッダー固定切替、セル直接編集、行・列の追加および行削除
- **矩形選択（ボックス／列選択）**: `Alt + ドラッグ` および `Alt + Shift + 矢印キー` による矩形選択、全行同時入力、コピー・カット・矩形ペースト
- **Markdown ライブプレビュー**: `.md` / `.markdown` ファイルを開いたときに右側のリサイズ可能ペインへ自動表示（GFM テーブル・タスクリスト・シンタックスハイライト付きコードブロック・Mermaid Flowchart / Sequence Diagram のネイティブ図描画対応、`Ctrl+Shift+M` で切替可）
- **大規模ログファイル高速閲覧**: 2 MB 超または 20,000 行超のファイルを自動で仮想スクロール高速モードで開き、100 万行クラスでも軽快にスクロール・ログフィルタ（一致行絞り込み）・先頭／末尾／行番号ジャンプ・行コピーが可能
- **日本語環境対応**: Windows / Linux / WSL の日本語フォントを自動検出し、UTF-8 マルチバイト文字を安全に処理
- **表示カスタマイズ**: ダーク／ライトテーマ切替、フォントサイズ変更（`10px`〜`32px`）、特殊文字（半角・全角スペース／タブ／LF・CRLF 改行／不可視文字）の強調表示、ドラッグ＆ドロップによるファイルオープン

## クイックスタート

### 必要環境

- Rust ツールチェーン（Edition 2021 対応、`cargo` / `rustc`）

### ビルドと起動

```bash
cargo run
```

### テストと Lint

```bash
cargo test
cargo clippy --all-targets --all-features --locked -- -D warnings
```

## ドキュメント

`rustpad` のドキュメントは [Diátaxis](https://diataxis.fr/) フレームワークに基づき、目的に応じて 4 種類に整理されています。

| 種別 | 目的 | ドキュメント |
| :--- | :--- | :--- |
| **Tutorial（学習）** | 初めて触る方向けのステップバイステップ体験 | [はじめての Rustpad](docs/tutorials/getting-started.md) |
| **How-to Guides（手順）** | 特定の作業を素早く達成するための手順書 | [CSV / TSV を列表示で編集する](docs/how-to/edit-csv-tsv.md)<br>[矩形選択で複数行を同時編集する](docs/how-to/rectangular-selection.md)<br>[Windows 向けリリースバイナリをビルドする](docs/how-to/build-for-windows.md) |
| **Reference（仕様）** | ショートカット・対応形式・設定値の一覧 | [ショートカット・対応形式・仕様リファレンス](docs/reference/shortcuts-and-formats.md) |
| **Explanation（解説）** | 内部構造と設計上の意図の理解 | [アーキテクチャと設計思想](docs/explanation/architecture.md) |
