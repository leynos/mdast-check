# 日本語メッセージカタログ (ja-JP)
#
# mdast-check が表示するすべてのメッセージをここに定義します。`ortho_config`
# の組み込みカタログは無効化しているため (src/cli/l10n/localizer.rs 参照)、
# このファイルが `clap-error-*` の文言とヘルプ見出し、およびクレート自身の
# メッセージを受け持ちます。項目が欠けると、選択した言語ではなく `clap` の
# 英語が表示されます。
#
# 識別子の命名規則と、`*-usage` / `*-version` / `*-long_version` を定義しては
# ならない理由は docs/translators-guide.md を参照してください。プレースホルダー
# (例: { $path }) と、バッククォートで囲んだリテラル (フラグ名や変数名) は
# 翻訳せず、そのまま保持します。

mdast-check-about = Markdown 文書の構文木を JSON Schema に対して検証します。
mdast-check-validate-about = 1 つの Markdown 文書をスキーマに対して検証します。

mdast-check-args-help-help = ヘルプを表示します。
mdast-check-args-version-help = バージョンを表示します。

mdast-check-validate-args-document-help = 検証する Markdown 文書。標準入力には `-` を使います。
mdast-check-validate-args-document-value_name = パス
mdast-check-validate-args-schema-help = 検証に使う JSON Schema 文書。
mdast-check-validate-args-schema-value_name = パス
mdast-check-validate-args-schema_format-help = スキーマの言語。`json` または `markdoc`。省略時はファイル拡張子で判定します。
mdast-check-validate-args-schema_format-value_name = 形式
mdast-check-validate-args-config-help = 設定を読み込む構成ファイル。
mdast-check-validate-args-config-value_name = パス
mdast-check-validate-args-format-help = 診断の形式。`human` または `json`。
mdast-check-validate-args-format-value_name = 形式
mdast-check-validate-args-fail_fast-help = 表示可能な最初の検証エラーで停止します。`--fail-fast` または `--fail-fast=BOOL` を受け付けます。
mdast-check-validate-args-fail_fast-value_name = 真偽値
mdast-check-validate-args-help-help = ヘルプを表示します。
mdast-check-validate-args-version-help = バージョンを表示します。
mdast-check-validate-args-max_errors-help = 報告する検証エラーをこの件数までに制限します。終了状態は非ゼロのままです。
mdast-check-validate-args-max_errors-value_name = 件数
mdast-check-validate-args-quiet-help = 成功時の出力を抑制します。`--quiet` または `--quiet=BOOL` を受け付けます。
mdast-check-validate-args-quiet-value_name = 真偽値

mdast-check-msg-usage-heading = 使用法
mdast-check-msg-options-heading = オプション
mdast-check-msg-commands-heading = コマンド
mdast-check-msg-try-help = 詳細は '--help' を実行してください。

mdast-check-msg-value-empty = { $key } を空にすることはできません。
mdast-check-msg-value-schema-dash-reserved = { $key } に `-` は使えません。`-` は文書の標準入力を意味します。`-` という名前のファイルには `./-` と書いてください。
mdast-check-msg-value-invalid-format = { $key } は `human` または `json` である必要があります。`{ $value }` は使えません。
mdast-check-msg-value-invalid-schema-format = { $key } は `json` または `markdoc` である必要があります。`{ $value }` は使えません。
mdast-check-msg-value-invalid-boolean = { $key } は `true` または `false` である必要があります。`{ $value }` は使えません。
mdast-check-msg-value-not-positive = { $key } は 1 以上の整数である必要があります。`{ $value }` は使えません。
mdast-check-msg-missing-value = { $argument } には値が必要です。
mdast-check-msg-missing-document = 文書が指定されていません。パスを `--document` に渡すか、標準入力には `-` を指定してください。
mdast-check-msg-missing-schema = スキーマが指定されていません。`--schema` を渡すか、環境変数 `MDAST_CHECK_CMDS_VALIDATE_SCHEMA` を設定するか、構成ファイルの `[cmds.validate]` に `schema` を設定してください。
mdast-check-msg-config-file-missing = 構成ファイル { $path } を読み込めません。ファイルが見つかりません。
mdast-check-msg-config-not-regular = 構成ファイル { $path } を読み込めません。通常のファイルではありません。
mdast-check-msg-config-malformed = 構成ファイル { $path } を読み込めません。ファイルが壊れているか、有効な TOML ではありません。
mdast-check-msg-config-unsupported-format = 構成ファイル { $path } を読み込めません。対応していないファイル形式です。TOML を使用してください。
mdast-check-msg-config-unreadable = 構成ファイル { $path } を読み込めません。ファイルを読み取れませんでした。
mdast-check-msg-config-expected-string = 構成ファイル { $path }: `{ $key }` は文字列である必要があります。
mdast-check-msg-config-expected-boolean = 構成ファイル { $path }: `{ $key }` は `true` または `false` である必要があります。
mdast-check-msg-config-expected-integer = 構成ファイル { $path }: `{ $key }` は 1 以上の整数である必要があります。
mdast-check-msg-config-expected-table = 構成ファイル { $path }: `{ $key }` はテーブルである必要があります。
mdast-check-msg-config-path-unresolved = 構成ファイル { $path } を作業ディレクトリに対して解決できません。
mdast-check-msg-config-working-directory-non-utf8 = 構成ファイル { $path } を作業ディレクトリに対して解決できません。作業ディレクトリが UTF-8 として正しくありません。
mdast-check-msg-config-merge-failed = 構成された設定値を結合できません。
mdast-check-msg-config-unknown-key = { $path }: 不明な構成キー `{ $key }` です。`[cmds.validate]` で指定できるのは schema、schema_format、format、fail_fast、max_errors、quiet です。
mdast-check-msg-config-extends-cycle = 構成ファイル { $path } が循環して自身を extends しています。{ $chain }
mdast-check-msg-config-extends-non-empty = 構成ファイル { $path }: `extends` は空でない文字列である必要があります。
mdast-check-msg-env-unknown-variable = 不明な環境変数 { $variable } です。使用できる名前は MDAST_CHECK_CMDS_VALIDATE_SCHEMA、MDAST_CHECK_CMDS_VALIDATE_SCHEMA_FORMAT、MDAST_CHECK_CMDS_VALIDATE_FORMAT、MDAST_CHECK_CMDS_VALIDATE_FAIL_FAST、MDAST_CHECK_CMDS_VALIDATE_MAX_ERRORS、MDAST_CHECK_CMDS_VALIDATE_QUIET です。
mdast-check-msg-env-non-utf8 = 環境変数 { $variable } が UTF-8 として正しくありません。
mdast-check-msg-validation-unavailable = 文書の検証はまだ実装されていません。
mdast-check-msg-diagnostic = エラー: { $message }

clap-error-missing-argument = 必須の引数がありません: { $argument }
clap-error-unknown-argument = 不明な引数です: { $argument }
clap-error-invalid-value = { $argument } の値が不正です: { $value }
clap-error-value-validation = { $argument } の値が不正です: { $value }
clap-error-missing-subcommand = サブコマンドがありません。次のいずれかを指定してください: { $valid_subcommands }
clap-error-invalid-subcommand = 認識できないサブコマンドです: { $subcommand }
clap-error-argument-conflict = { $argument } が複数回指定されました。1 回だけ指定してください。
clap-error-invalid-utf8 = 引数が UTF-8 として正しくありません。
clap-error-no-equals = { $argument } はフラグと値を `=` で区切って指定してください。
clap-error-too-many-values = { $argument } に値が多すぎます。
clap-error-too-few-values = { $argument } の値が足りません。
clap-error-unexpected-argument = 予期しない引数です: { $argument }
clap-error-invalid-utf8-argument = 引数が UTF-8 として正しくありません。
