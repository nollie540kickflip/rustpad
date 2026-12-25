# ショートカット・対応形式・仕様リファレンス

`rustpad` のキーボードショートカット、対応ファイル拡張子、CSV / TSV パーサー仕様、日本語フォント探索パス、UI 既定値の一覧です。

## キーボードショートカット

macOS では `Ctrl` を `Cmd` に読み替えてください（`egui::Modifiers::COMMAND`）。

### ファイル・タブ操作

| ショートカット | 動作 |
| :--- | :--- |
| `Ctrl+N` | 新規タブを作成 |
| `Ctrl+O` | ファイルを開くダイアログを表示 |
| `Ctrl+S` | 上書き保存（無題の場合は名前を付けて保存） |
| `Ctrl+Shift+S` | 名前を付けて保存 |
| `Ctrl+W` | アクティブなタブを閉じる |

### 編集・検索・置換

| ショートカット | 動作 |
| :--- | :--- |
| `Ctrl+F` | 検索バーを開く |
| `Ctrl+H` | 検索・置換バーを開く |
| `Enter`（検索欄フォーカス時） | 次の一致へ移動 |
| `Shift+Enter`（検索欄フォーカス時） | 前の一致へ移動 |
| `Esc`（検索バー表示時） | 検索バーを閉じる |

### 表示

| ショートカット | 動作 |
| :--- | :--- |
| `Ctrl++` / `Ctrl+=` | 文字サイズを大きくする（最大 `32px`） |
| `Ctrl+-` | 文字サイズを小さくする（最小 `10px`） |
| `Ctrl+0` | 文字サイズを既定値（`15px`）にリセット |
| `Ctrl+Shift+E` | テキスト表示と列表示（テーブル）を切替 |
| `Ctrl+Shift+M` | 右側 Markdown プレビューの表示／非表示を切替 |
| `Ctrl+Shift+W` | 特殊文字（半角・全角スペース／タブ／改行／不可視文字）の表示を切替 |

### 矩形選択（テキスト表示モード）

| 操作 / ショートカット | 動作 |
| :--- | :--- |
| `Alt + ドラッグ` | マウスで矩形範囲を選択 |
| `Alt + Shift + ↑ / ↓ / ← / →` | 矩形選択を開始・拡張（幅 0 の縦キャレット作成を含む） |
| `Ctrl+C` | 矩形範囲を改行区切りテキストとしてコピー |
| `Ctrl+X` | 矩形範囲をカットし、幅 0 の縦キャレットへ収束 |
| `Ctrl+V` | 単一行なら全選択行へ一括挿入、複数行なら行単位で矩形ペースト |
| `Backspace` / `Delete` | 選択範囲削除、または幅 0 時に全選択行の前後 1 文字を削除 |
| `Tab` | 全選択行へ半角スペース 4 つを挿入 |
| `Esc` / 通常クリック / 修飾なし矢印キー | 矩形選択を解除 |

### 列選択（CSV / TSV 列表示モード）

| 操作 / ショートカット | 動作 |
| :--- | :--- |
| 列ボタン（`A`, `B`, `C`...）クリック | 単一列を選択 |
| 列ボタン `Shift + クリック` | 範囲で複数列を選択 |
| 列ボタン `Ctrl + クリック` | 列の選択を追加・解除 |
| `Ctrl+X`（セル未フォーカス時） | 選択列を切り取り |
| `Ctrl+C`（セル未フォーカス時） | 選択列をコピー |
| `Ctrl+V`（セル未フォーカス時） | 選択列の右側に列として貼り付け |
| `Delete` / `Backspace`（セル未フォーカス時） | 選択列を削除 |
| `Esc`（セル未フォーカス時） | 列選択を解除 |

---

## 対応ファイル拡張子・表示名

`src/editor/document.rs` の `detect_language()` / `language_display_name()` で自動判定される拡張子一覧です。大文字・小文字は区別されません。

| 拡張子 | 内部キー | ステータスバー表示名 | 初期表示モード |
| :--- | :--- | :--- | :--- |
| `.rs` | `rs` | Rust | テキスト |
| `.py` | `py` | Python | テキスト |
| `.js`, `.mjs`, `.cjs` | `js` | JavaScript | テキスト |
| `.ts`, `.mts`, `.cts` | `ts` | TypeScript | テキスト |
| `.jsx` | `jsx` | JSX | テキスト |
| `.tsx` | `tsx` | TSX | テキスト |
| `.json` | `json` | JSON | テキスト |
| `.toml` | `toml` | TOML | テキスト |
| `.yaml`, `.yml` | `yaml` | YAML | テキスト |
| `.md`, `.markdown` | `md` | Markdown | テキスト（**右側プレビュー自動表示**） |
| `.html`, `.htm` | `html` | HTML | テキスト |
| `.css` | `css` | CSS | テキスト |
| `.c`, `.h` | `c` | C | テキスト |
| `.cpp`, `.cc`, `.cxx`, `.hpp` | `cpp` | C++ | テキスト |
| `.go` | `go` | Go | テキスト |
| `.java` | `java` | Java | テキスト |
| `.sh`, `.bash`, `.zsh` | `sh` | Shell | テキスト |
| `.sql` | `sql` | SQL | テキスト |
| `.xml` | `xml` | XML | テキスト |
| `.csv` | `csv` | CSV | **列表示（区切り: `,`）** |
| `.tsv` | `tsv` | TSV | **列表示（区切り: `\t`）** |
| `.log` | `log` | Log | テキスト（2 MB / 20,000 行超は**高速閲覧モード**） |
| その他 / 拡張子なし | `txt` | Plain Text | テキスト（2 MB / 20,000 行超は**高速閲覧モード**） |

---

## CSV / TSV パーサー・シリアライザー仕様

`src/editor/table.rs` の `TableData` が提供する仕様です。

| 項目 | 仕様 |
| :--- | :--- |
| 対応区切り文字 | カンマ（`Delimiter::Comma`）、タブ（`Delimiter::Tab`） |
| クォート仕様 | RFC 4180 準拠（ダブルクォート内の区切り文字・`""` エスケープ・セル内改行に対応） |
| 再シリアライズ時のクォート条件 | 値に区切り文字・`"`・`\n`・`\r` を含むセルのみ自動でダブルクォート囲み |
| 改行コード保持 | 読み込み時の `CRLF`（`\r\n`）または `LF`（`\n`）および末尾改行の有無を保持 |
| UTF-8 BOM 保持 | 先頭 BOM（`\u{FEFF}`）を検出・保持して再シリアライズ時に復元 |
| 不揃い列数（Ragged Rows） | 最大列数に合わせて表示し、不足列へのセル編集時に空文字で自動パディング |
| ヘッダー行既定値 | 1 行目をヘッダー固定（`table_has_header = true`、タブ単位でオン／オフ切替可能） |

---

## 対応文字コード・改行コード

ステータスバー右側のクリックメニュー、または **「ファイル」** / **「編集」** メニューから変換・開き直しを行えます。

| 項目 | 対応一覧 |
| :--- | :--- |
| 文字コード | `UTF-8`、`UTF-8 (BOM)`、`Shift_JIS`、`EUC-JP`、`UTF-16 LE`、`UTF-16 BE`（読み込み時に自動判定、指定文字コードでの開き直し・保存時変換に対応） |
| 改行コード | `LF (\n)`、`CRLF (\r\n)`、`CR (\r)`（混在検出および一括統一変換に対応） |

---

## 日本語フォント自動探索パス

起動時（`src/platform/fonts.rs`）に以下の優先順でフォントファイルを探索し、最初に見つかった 1 つを `Proportional` / `Monospace` 両ファミリーのフォールバックへ登録します。

| 環境 | 探索パス（優先順） |
| :--- | :--- |
| **Windows** | 1. `C:\Windows\Fonts\BIZ-UDGothicR.ttc`<br>2. `C:\Windows\Fonts\YuGothM.ttc`<br>3. `C:\Windows\Fonts\meiryo.ttc`<br>4. `C:\Windows\Fonts\msgothic.ttc` |
| **Linux** | 5. `/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc`<br>6. `/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc`<br>7. `/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc`<br>8. `/usr/share/fonts/truetype/fonts-japanese-gothic.ttf`<br>9. `/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf` |
| **WSL** | 10. `/mnt/c/Windows/Fonts/BIZ-UDGothicR.ttc`<br>11. `/mnt/c/Windows/Fonts/YuGothM.ttc`<br>12. `/mnt/c/Windows/Fonts/meiryo.ttc`<br>13. `/mnt/c/Windows/Fonts/msgothic.ttc` |

---

## ウィンドウ・UI 既定値

| 項目 | 値 | 定義箇所 |
| :--- | :--- | :--- |
| 初期ウィンドウサイズ | `1100 × 750` px | `src/main.rs` |
| 最小ウィンドウサイズ | `600 × 400` px | `src/main.rs` |
| ドラッグ＆ドロップ | 有効 | `src/main.rs` |
| 初期テーマ | ダークモード（`dark_mode = true`） | `src/app.rs` |
| フォントサイズ | 既定 `15.0` px（範囲 `10.0`〜`32.0` px） | `src/app.rs` |
| ステータスメッセージ表示時間 | `4` 秒 | `src/app.rs` |
| 文字エンコーディング | UTF-8 | `src/editor/document.rs` |
