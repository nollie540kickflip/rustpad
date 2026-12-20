# Windows 向けリリースバイナリをビルドする

このガイドでは、Linux または WSL 環境から Windows（64-bit）向けのスタンドアロン実行ファイル（`rustpad.exe`）をクロスビルドする手順を説明します。

## 1. クロスビルド用ツールチェーンを導入する

Rust の `x86_64-pc-windows-gnu` ターゲットと、MinGW-w64 のリンカ・コンパイラをインストールします。

```bash
rustup target add x86_64-pc-windows-gnu
```

Ubuntu / Debian 系 Linux（WSL を含む）の場合、MinGW-w64 は以下で導入できます。

```bash
sudo apt update
sudo apt install -y mingw-w64
```

導入確認:

```bash
rustup target list --installed | grep x86_64-pc-windows-gnu
which x86_64-w64-mingw32-gcc
```

## 2. リリースビルドを実行する

プロジェクトルートで以下を実行します。

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

## 3. 成果物を確認して実行する

ビルドが成功すると、以下のパスに実行ファイルが生成されます。

```text
target/x86_64-pc-windows-gnu/release/rustpad.exe
```

### 配布・実行時の仕様

- **コンソールウィンドウ非表示**: リリースビルドでは `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` が有効になるため、ダブルクリック起動時に背景のコマンドプロンプトは開きません。
- **日本語フォントの自動読み込み**: Windows 上では `C:\Windows\Fonts\` から `BIZ-UDGothicR.ttc` → `YuGothM.ttc` → `meiryo.ttc` → `msgothic.ttc` の順で日本語フォントを自動検出して読み込みます。
- **単一バイナリ配布**: 生成された `rustpad.exe` を Windows 環境へコピーするだけでそのまま起動できます。

---

## GitHub Actions で MSVC リリースビルドを自動生成する

`.github/workflows/release-windows.yml` により、`windows-latest`（`x86_64-pc-windows-msvc`）環境でのリリースビルドを自動実行できます。

### タグプッシュで GitHub Release を作成する

```bash
git tag v0.1.0
git push origin v0.1.0
```

`v*` 形式のタグをプッシュすると、自動ビルド後に GitHub Release が作成され、`rustpad.exe` が添付されます。

### 手動実行で Artifact を取得する

1. GitHub リポジトリの **Actions** タブを開き、**「Release Windows (MSVC)」** を選択します。
2. **「Run workflow」** をクリックして実行します。
3. 完了後、Artifacts 一覧の `rustpad-windows-x86_64-msvc` から `rustpad.exe` をダウンロードできます。
