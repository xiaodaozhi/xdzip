# コマンドラインのランタイム契約

[English](../../engineering/command-line.md) | [简体中文](../../zh-CN/engineering/command-line.md) | [繁體中文](../../zh-TW/engineering/command-line.md) | 日本語 | [한국어](../../ko-KR/engineering/command-line.md) | [Français](../../fr-FR/engineering/command-line.md) | [Deutsch](../../de-DE/engineering/command-line.md) | [Español](../../es-ES/engineering/command-line.md) | [Português (Brasil)](../../pt-BR/engineering/command-line.md) | [Русский](../../ru-RU/engineering/command-line.md)

CLI は独立した Rust ホストで、同じ `xdzip-runtime` を通して形式と安全な I/O のサービスを呼び出します。Qt、QML、画面セッションには依存しません。7z、RAR、CAB、ISO、UDF は引き続き同梱の隔離ワーカーを使い、別の展開ツールを PATH から探しません。プラットフォームとアーキテクチャーは[サポート方針](support-policy.md)に従います。独立した Linux CLI に X11 は不要です。実行にはシステムの OpenSSL 3 と証明書、ビルドにはさらに libssl-dev と pkg-config が必要です。

`v0.2.0` 以降の公式リリースは三つのプラットフォーム向けの独立 CLI パッケージを提供し、デスクトップパッケージには非公開 CLI を含めます。以前のリリースファイルは遡って変更されません。ダウンロードは[リリース](https://github.com/xiaodaozhi/xdzip/releases)を参照してください。ソースからのビルド、インストール、更新の境界は以下の節と[リリースプロトコル](release-protocol.md)に記載します。実装と受け入れの進捗は [#254](https://github.com/xiaodaozhi/xdzip/issues/254) で追跡します。

作成または追加に成功すると、`data.output` に名前の競合を解決した後の実際のパスが入ります。分割時は先頭の巻を返します。同じ組の番号付きの巻が一つでもあれば名前が競合し、組全体の名前を変更しても ZIP または 7z の拡張子は維持されます。出力全体を明示的にスキップすると成功となり、スキップしたアーカイブは一つ、出力巻はゼロ、パスは空です。キャンセルの終了コードは 130 です。テキストと JSON は形式の宣言に応じた検査内容を示します。

## 使用方法と出力

```sh
xdzip --help
xdzip version
xdzip list archive.zip --json
xdzip volumes data.zip.002 -C output
xdzip volumes data.7z.001 -C output --volume-size 10MiB
xdzip add data.zip.001 notes.txt --save-as edited.zip
xdzip add data.zip.001 notes.txt --conflict overwrite --save-as revised.zip
xdzip delete data.7z.002 notes.txt --save-as cleaned.7z
xdzip rename data.zip.001 old.txt new.txt --save-as renamed.zip
xdzip recover damaged.zip --json
xdzip recover damaged.zip -C output --json
xdzip analyze archive.zip --json
xdzip diff old.zip current.zip --text --json
xdzip diff ./baseline current.zip --extract-to ./changes
xdzip find archive.zip "ext:txt,md -draft" --in docs --limit 20 --json
xdzip search archive.zip "invoice" --filter ext:txt --depth 1 --jsonl
xdzip duplicates archive.zip --json
xdzip sync archive.zip ./source --dry-run --json
xdzip sync archive.zip ./source --apply --proof PREVIEW_PROOF
xdzip extract archive.zip docs/ -C output
xdzip extract archive.zip --entry-id 3 -C output
xdzip extract archive.zip -C output --dry-run --json
xdzip extract archive.zip -C output --exclude-type log --strip-components 1 --new-only
xdzip extract archive.zip -C output --flat --update-only --dry-run
xdzip create backup.7z docs/ --level normal
xdzip create data.iso docs/
xdzip create data.udf docs/
xdzip add data.iso extra.txt --into docs
xdzip create portable.sfx.exe docs/ --level normal
xdzip create private.zip docs/ --encrypt --password-stdin
xdzip create project.zip docs --method zstd --level best
xdzip create notes.txt.bz2 notes.txt
xdzip create docs.tar.bz2 docs
xdzip create notes.txt.br notes.txt
xdzip create docs.tar.br docs
xdzip add backup.zip notes.txt --into docs
xdzip add protected.7z notes.txt --password-stdin
xdzip test backup.zip
xdzip update --check
xdzip update --download --output downloads
xdzip update --yes
xdzip update --status
xdzip gui archive.zip
```

**展開プレビュー**  選択がない場合はアーカイブ全体を確認します。暗黙のフォルダーを含むファイルやフォルダーも選択できます。展開後の上限は 100,000 件です。見積もりには置換ファイルの全サイズが含まれ、ファイルシステムの負荷は含まれません。取得できない場合は不明と表示されます。展開時に元ファイル、出力先、競合を再確認します。変更や操作により最終パスが変わる場合があります。カスタムルールではリンクを復元できません。

`--dry-run`  プレビューではファイルを書き込みません。`--json` を指定すると、`data.entries` に各項目の処理、`summary` に集計結果が表示されます。

| オプション | 動作 |
| --- | --- |
| `--exclude-type log,tmp` | 拡張子で除外 |
| `--update-only` | 既存ファイルのみ置換 |
| `--new-only` | 存在しないファイルのみ追加 |
| `--strip-components 1` | 先頭のパス要素を削除 |
| `--flat` | すべてのファイルを同じフォルダーに配置 |

パスが残らない項目はスキップします。同じフォルダーにまとめると空のフォルダーは残りません。

`--output` は `update --download` で使用できます。管理対象のインストールは専用キャッシュを使い、実際にデコードするファイルのダイジェストを署名済みマニフェストと照合します。`setup` が中断した場合は、一致する登録を再開するか、残った登録ファイルを削除できます。

引数なしまたは `--help` ではヘルプを表示します。`version`、`--version`、`--version-json` は `VERSION.json` とビルド時の Git 状態に基づく識別情報を報告します。`--version-json` は product、version、build、revision、dirty、component、channel、configuration、distribution、platform、architecture を含む独立したオブジェクトを出力します。ヘルプとメッセージの言語は `--language zh-CN|en-US` で選べます。既定では `LC_ALL`、`LC_MESSAGES`、`LANG` を順に調べ、選択値が `zh` で始まる場合は中国語を使います。公開識別子とエラーコードは英語です。`l`、`x`、`c`、`a`、`t` はそれぞれ `list`、`extract`、`create`、`add`、`test` の別名です。ファイル引数をそのまま渡すには `--` を使います。

`--json` を指定すると、stdout は固定フィールド schema_version（1）、command、status、error_code、data、summary、warnings を持つ JSON オブジェクトを必ず一つ出力します。不明なサイズは null です。共通の圧縮 TAR ストリームを共有する子も含まれます。DEB の生 ar メンバーは正確な圧縮後サイズを保持します。リストの data は形式とエントリーを含み、各エントリーには id、path、display_name、size、packed_size、method、effective_method、directory、link、payload_supported、encrypted、warning が含まれます。path は固定された有効な名前で、不正または解決できない名前は null です。display_name はエスケープ表示専用です。タスクの summary は実際に読んだ、デコードした、検証した、確定した、スキップした件数と、ディレクトリー・分割数を含み、クリーンアップ警告や不確かな結果も保持します。

WinZip AES 項目では method は ZIP ヘッダーの方式 ID、effective_method は判明した内部圧縮方式の ID です。独立した内部方式がなければ null です。

進捗、エラー、対話的な問い合わせは stderr に出力します。JSON、非端末、または `--non-interactive` の呼び出しでは問い合わせません。パスワードや競合の判断が不足すると、待機中のタスクをキャンセルしてクリーンアップを待ち、interaction_required を返します。終了コードは 0 が成功または明示的な引き渡し、1 が失敗・部分完了・クリーンアップ警告、2 が不正な引数、3 が必要な対話・権限・インストール条件の不足、130 が確認済みキャンセルです。明示的なスキップは実行された方針で、スキップ数は別に報告します。キャンセルが受け入れられず確定が完了している場合は、実際の完了結果を保持します。

<a name="xdzip-archive-behavior"></a>

## アーカイブの動作

`search` は大文字と小文字を区別し、各テキストファイルで最初に一致する文字列を返します。`--in` と `--filter` で対象を絞り、`--depth` で入れ子の深さを 0〜8 に設定します（既定は 0）。JSON の行番号は 1 から、UTF-16 の列オフセットは 0 から始まります。`duplicates` はファイルを変更せずに内容を検証して分類します。検査が不完全な場合は 1 を返します。

`sync ARCHIVE DIRECTORY` はローカルフォルダーの内容を既存のアーカイブに同期する計画を表示します。書き込みには `--apply`、変更されたファイルの上書きにはさらに `--overwrite` が必要です。アーカイブにしかないファイルは保持されます。削除するには `--mirror` で確認し、`--apply --mirror --delete` で実行します。許可が足りない場合は 3 を返します。実行時に `--proof` に確認時の `data.proof` を指定すると、計画が変わった場合に書き込みを拒否します。

`search`、`duplicates`、`sync`、`find`、`diff`、`analyze` では `--json` または `--jsonl` を選べます。後者は `data` 直下の配列の要素を 1 行ずつ出力し、`type` に配列名を入れます。結果が空でも最後の `summary` に `exit_code` が入ります。レポートがない場合のエラーは `stderr` に出力します。

`diff`は基準、現在の順で比較します。片方はフォルダーでも構いません。`--exact` で内容を確認し、`--text` で制限付きのテキスト差分も表示します。`--extract-to` は確認後に 2 番目のアーカイブから展開します。読込失敗時は終了コード 1 で展開しません。各側は 20,000 ファイル、名前は合計 4 MiB までです。内容確認は各ファイル 64 MiB、比較全体 512 MiB までです。

`analyze`は通常ファイルの索引メタデータのみを分析します。JSON の `data` はデスクトップ版の出力と同じです。`ratio_percent` は元サイズに対する圧縮後のサイズの割合です。不明な値、個別に割り当てられない共有サイズ、分母がゼロの比率は `null` です。各ランキングは上位 20 件までです。フォルダーと種類ごとに最大 8192 ラベル、合計 4 MiB まで保持し、残りは `other` にまとめます。

`find` はデスクトップと同じ検索規則です。`--in` でフォルダー、`--offset` と `--limit` で結果ページを指定します。同名項目は `id` で区別します。`find` はワイルドカード、`extract` は正確なパスを使用します。 [詳細検索とクイックフィルター](../user-guide/browse.md)

`list` は物理レコードを返し、重複を保持します。`extract` はスラッシュ区切りで、大文字小文字を区別した完全かつ正確な有効メンバーパスを受け付けます。ディレクトリーは再帰的に展開し、ルート以下の階層を保持します。重複パスには `ambiguous_member` を返します。`list` が返す 1 から始まる数値 ID を `--entry-id` で指定し、複数 ID にはフラグを繰り返します。明示されたパスや ID を解決できなければ、出力先ディレクトリーの作成前に失敗します。stdin からのアーカイブ読み取り、展開内容の stdout 出力は対応していません。

`--limit` または `--offset` を指定するとページ分割します。オフセットは 0 から始まり、最大 1,000,000 です。`--limit` のみならオフセットは 0、`--offset` のみならリミットは 128 です。リミットの有効範囲は 1～4,096 です。JSON の `data` は `offset`、`total`、null になり得る `next_offset` を含みます。`summary.entries` は実際に返した行数です。通常の単一ファイル ZIP/ZIP64 は 100 万件をインデックスできますが、ページ分割しない一覧は合計 100,000 件を超えると拒否します。どちらもシリアライズした JSON 行と表示テキストを合わせて 16 MiB の予算を使います。超過時は部分行を返さず `resource_limit` を返します。ページ境界によって物理 ID は変わりません。[大規模アーカイブのインデックス](large-index.md)を参照してください。

extract の既定の出力先は現在のディレクトリーです。`-C` が存在しないディレクトリーを指定した場合、無条件に再帰作成せず、最も近い既存の安全な親からコンポーネントごとに権限を取得します。出力先、ソースの識別情報、リンク、Unicode・大文字小文字の衝突、ステージング、検証、確定は引き続き[安全な展開](zip-safe-extraction.md)と[ファイル名のエンコーディング](filename-encoding.md)に従います。展開で名前が競合すると既定で名前を変更し、`--conflict ask|skip|rename|overwrite` で明示的に方針を選びます。`--allow-high-ratio` は高い圧縮率だけを確認し、厳格なリソース制限を解除しません。

`create` は出力の[拡張子](format-registry.md)からプロファイルを選び、出力先の親ディレクトリーが存在する必要があります。`--level store|fast|normal|best` は選択プロファイルに対して検証します。通常の TAR と ISO はレベルを省略するか `store` を使います。LHA（`.lzh` または `.lha`）は `fast`、`normal`、`best` に LH5 のレベル 1、6、9 を使います。ZIP と 7z は `--encrypt` と `--volume-size` に対応し、7z はプロファイルに応じて `--encrypt-names` と `--solid` にも対応します。分割サイズには正の整数のバイト数または `KiB`、`MiB`、`GiB` の接尾辞を指定できます。選択プロファイルに未対応の引数は書き込み前に失敗します。

ZIP の既定は Deflate です。方式 93 には **ZIP (Zstandard)** または `--method zstd` を選びます。展開側も対応が必要です。ZIP SFX は Store と Deflate のみ対応します。

[除外ルール](zip-creation.md)ごとに `--exclude` を指定し、シェルで展開されないようにパターンを引用符で囲みます。無効な場合は `invalid_exclusion` を返します。

```sh
xdzip create project.zip project --exclude "*.tmp" --exclude "cache/" --json
```

パスワードは端末の非表示入力または `--password-stdin` からの UTF-8 一行だけで渡します。改行は除きますがパスワード自体の前後は削りません。対話式の暗号化作成では二度の確認が必要です。平文パスワードの引数は拒否し、環境変数からパスワードを読まず、設定やログに書きません。長さとゼロ化は[パスワード契約](password-extraction.md)と[作成契約](zip-creation.md)に従います。

`add` はホストに更新を提出し、既定ではアーカイブのルートを使います。`--into` はアーカイブ相対名で既存の安全なディレクトリーを選びます。アーカイブ内のパスが完全に一致すると、追加は中止されます。内部移動はデスクトップ操作です。CLI は対応する形式・レコード、入力保護、一時的な再構築、最終置換について[アーカイブ変更](archive-transfers.md)の検証を共有します。`test` はメンバーファイルを生成せずアーカイブ全体を検証します。JSON の `data.check_kind` は[アーカイブ検証](archive-checking.md)で定義された完了検査の強さを示します。

対話型端末では `test` が進捗を表示します。JSON の `summary.physical_records` は明示的なディレクトリと重複名を含む全レコード数です。`summary.verified_records` はエラーやキャンセルの場合も検査が完了した件数のみを示します。`summary.verified_files` はディレクトリを除きます。

各 CLI 操作は独立したランタイムを持ち、デスクトップのブラウズセッションには参加しません。Ctrl+C や終了シグナルは協調的なキャンセルを要求し、終端状態、クリーンアップ、ランタイムの終了を待ちます。既に確定したファイルは残ります。共有サービスの `submit_wait` は短い状態ロックだけを順に取得し、キューの空きは待たず GUI の非ブロッキング受け入れを変更しません。カタログページは物理エントリー最大 128 件です。SelectMembers の件数と名前の既存予算を維持し、すべてのリクエストは不変のセッション識別情報に結び付きます。

<a name="xdzip-build-and-command-installation"></a>

## ビルドとコマンドのインストール

```sh
python3 scripts/cli.py build
python3 scripts/cli.py test
python3 scripts/cli.py package --output build/package/cli
build/cli/bin/xdzip --help
```

この入口はリポジトリーで固定した Rust、CMake、プラットフォームの C++ ツールチェーン、既存の隔離ワーカーを使い、Qt を必要としません。Windows のパッケージ作成には、固定されたアプリローカル VC++ ランタイムと元のライセンスを用意する既存の `prepare-windows-runtime.py` も必要です。Qt の統一ビルド入口も、GUI 実行ファイル、アプリアイコン、関連付け入口の名前を変えずに非公開 cli ディレクトリーに CLI をビルドします。

macOS 同梱 CLI の実行ファイルは `Contents/Helpers/cli/` にあります。通常のコンテキスト JSON は `Contents/Resources/xdzip-cli-context.json` にあり、アプリのリソース署名で保護されます。CLI は固定の Contents/Helpers/cli 構造でのみこのリソースを発見し、スキーマ、デスクトップ種別、固定された GUI 相対パスを検証します。マーカーがなければポータブルの識別情報とし、不正なマーカーは拒否します。繰り返しビルドでは Helpers 内の古い生成マーカーを削除します。構造エラーの修正のために署名検証を緩めてはいけません。

新しいデスクトップバンドルはコンテキストに `worker_relative` も宣言し、デスクトップの形式ワーカーを共有します。受け入れるのはプラットフォーム固定の相対パスだけです。Windows では隣接するデスクトップワーカー、macOS では `Contents/MacOS/xdzip-native-codec`、Linux ではビルドに隣接するか配布された `bin/` のワーカーです。ワーカーがない、リンクである、または想定外の場合、PATH や別のコピーを探さずコンテキストを拒否します。このフィールドのない旧コンテキストと独立・管理対象 CLI パッケージは隣接ワーカーの検索を維持します。開発者の明示的なワーカー上書きは引き続き優先します。配布時の検索は `scripts/check-cli.py --default-worker` で検証します。通常のテスト上書きだけでは証明できません。

独立パッケージを展開したら bin/xdzip を実行し、Windows では .exe を付けます。`bin/xdzip setup` はユーザー単位の安定した入口とバージョン付きランタイムディレクトリーを明示的にインストールします。Unix の既定入口は ~/.local/bin、Windows はユーザー LocalAppData の xdzip/cli/bin です。管理ディレクトリーはプラットフォームのユーザーデータ位置を使います。`--bin-dir` と `--install-dir` で位置を明示的に変更できます。ユーザーが自分でディレクトリーを PATH に追加し、ツールはシェルの起動ファイルを変更しません。既存の入口や登録ファイルは上書きしません。

管理対象の識別情報には有効な installation.json が必要です。登録ファイルがなく versions という名前だけのディレクトリーはポータブルのままです。

実行中の Windows ランチャーを削除する場合、所有するコピーのハッシュが一致していれば同じコマンドディレクトリーの非公開 .xdzip-retired サブディレクトリーに移します。登録は直ちに削除し、結果に retained_launcher を記録します。後の明示的な setup は、上限付きの受領記録に含まれ、ハッシュが一致し、プロセスが終了したコピーだけを回収します。変更されたファイルは残し、上書きしません。バージョン付きディレクトリーに残った CLI で setup を再実行すれば登録を復元できます。

`distribution` フィールドはソースとリリースの識別情報を区別します。通常のソースビルドは、変更がなく Release 構成であっても確認とダウンロードのみ対応します。自動置換には、専用 Release パイプラインが付けた distribution 識別情報、有効な管理対象インストール、認証済みの対象署名がすべて必要です。

Windows デスクトップインストーラーの PATH オプションは既定でオフで、他の xdzip コマンドとの競合を拒否します。Mac/Linux ではデスクトップパッケージの非公開 CLI から setup を実行できます。デスクトップインストール内の CLI だけを登録し、個別に更新できるコアを外へコピーしません。`setup --remove` は、このツールが所有しハッシュを検証した入口と登録ファイルだけを削除します。バージョン付きディレクトリーと復旧資料は残し、ユーザー入力や使用中の可能性があるランタイムディレクトリーは削除しません。

安定ランチャーはシェルのエスケープを使いません。Unix では実際の CLI を exec し、Windows ではコンソール子プロセスを待ち、キャンセルと終了コードを転送します。アトミックな current.json ポインターが現在のランタイムディレクトリーを選びます。初回インストール、新バージョンの自己検証、ファイルの確定に失敗した場合、インストール成功の結果を返してはいけません。

## 更新、デスクトップへの引き渡し、復旧

update は現在のインストールを対象にします。独立 CLI は CLI だけを更新し、デスクトップパッケージ内の CLI はデスクトップ版全体を更新します。`--check` は照会、`--download` はダウンロードと検証、既定操作は確認後のインストール、`--status` は受領記録と実際の識別情報の確認を行います。`--yes` はこの更新だけを確認し、システム権限の代わりになりません。ポータブル、変更あり、ソース、識別不明のビルドは確認とダウンロードのみ可能です。独立 CLI の自動置換には管理対象で変更のない Release インストールが必要です。

CLI は固定の公開 GitHub Releases、チャネル、単調増加するビルド番号の規則を使います。三つのプラットフォームの CLI ファイルには独立した cli-release.json と cli-release.json.sig があり、埋め込み公開鍵で生バイトを検証してからサイズと SHA-256 を確認します。署名がないか鍵が信頼されない場合は手動取得の情報だけを提供し、不正な署名は明示的に失敗します。デスクトップ六パッケージ用 release.json は CLI エントリーを含まず、旧クライアントは元のプロトコルを使い続けます。

Windows では、`xdzip update --download --output` で共有書き込み権限のある通常のローカル NTFS ディレクトリに保存できます。XDZip はパッケージを検証してから、マニフェストと署名とともに保存します。3 つの名前のいずれかが使用済みの場合、既存のファイルは保持されます。 macOS では明示的なダウンロードを、条件を満たす[ローカル APFS 共有ディレクトリ](zip-safe-extraction.md#macos-shared-output)にも保存できます。

ネットワークは既定でシステム証明書と標準のプロキシ環境変数を使います。`--proxy` は資格情報のない HTTP/SOCKS5 プロキシ、`--no-proxy` は直接接続、`--mirror` は資格情報・クエリー・フラグメントのない HTTPS プレフィックスを選びます。元の GitHub URL、リダイレクト先ホスト、応答サイズ、タイムアウト、ダウンロード予算は引き続き制限されます。ネットワーク、TLS、オフライン、レート制限、互換性のある新バージョンがない結果を区別して報告します。自動ポーリングや再試行は行いません。

独立更新はユーザー所有の非公開ディレクトリーにステージングし、同じアーカイブランタイムで安全に展開します。固定された完全なファイル一覧と各ファイルのダイジェスト、製品、コンポーネント、ローカルのプラットフォームとアーキテクチャー、署名済みマニフェストのチャネルを検証し、ポインター切り替え前に新バージョンの `--version-json` 自己検証を実行します。トランザクションは相互排他的で、受領記録は対象の識別情報に結び付きます。失敗時は旧ポインターを保持するか明示的に復旧に入ります。自動ロールバックを装ってはいけません。

デスクトップの確認とダウンロードは、メインプログラムの GUI を使わないインストール識別入口だけを照会します。QApplication を作成せず、インストール受領記録も消費しません。インストール要求は同じユーザーの既存の単一インスタンスチャネルを通り、制限されたリクエストディレクトリーと候補バージョンだけを受け付けます。任意のコマンド、パッケージ、信頼ルートは受け付けません。リクエストと結果のファイルには Rust のネイティブなディレクトリー認可と安全な確定を再利用します。デスクトップコントローラーは候補を独立して再検証・照合し、「バージョン情報」、インストーラー、Sparkle、全タスクの終了バリアを再利用します。デスクトップ CLI タスクもインストールの使用中保護を保持し、インストールがタスクを破壊することはできません。

引き渡しが受け入れられた端末は handed_off だけを報告します。実際のインストールと復旧はデスクトップの受領記録と実行中の実際の識別情報に依存します。ダウンロードや引き渡しはインストール完了を意味しません。非対話モードは GUI やシステム権限が必要なデスクトップインストールを拒否します。インストールの安全性とネイティブ受け入れの境界は[更新契約](software-update.md)を参照してください。自動、ネイティブ、手動の受け入れは区別します。

`.iso` プロファイルはレベル 0 の非圧縮 ISO9660/Joliet データ画像を作ります。`--level` を省略するか `--level store` を使います。Windows x64 の `.sfx.exe` プロファイルは同梱された隣接 `xdzip-sfx.exe` を使って Store/Deflate ZIP を包みます。暗号化、ソリッドモード、分割を拒否します。[ISO 作成](iso-creation.md)と[自前 SFX 作成](sfx-creation.md)を参照してください。

UDF 1.02 単一ボリュームのデータ用イメージ。ファイルは 4 GiB 未満、名前は UCS-2 で 127 文字以内かつ UTF-8 で 255 バイト以内。起動用は非対応です。編集できるのは XDZip の ISO9660/Joliet データ配置に一致する ISO のみです。他の ISO と既存の UDF は読み取り専用です。

## チェックサムと一覧

既定は SHA-256 です。CRC32 は SFV、それ以外は 16 進数、空白 2 個、相対パスです。単一フォルダーがルートになり、複数入力では名前を保持します。検証の基準フォルダーを指定できます。UTF-8 一覧では絶対パス、親参照、リンク、重複名を拒否します。欠落や不一致では 1 を返します。一覧は新規保存のみです。作成時に書庫と一覧を一緒に公開し、上書きしません。

```text
xdzip hash -a sha256 -o SHA256SUMS photos
xdzip hash --check SHA256SUMS photos
xdzip hash --archive backup.zip --member docs/ -a crc32 -o docs.sfv
xdzip hash --archive backup.zip --check docs.sfv
xdzip create backup.zip docs --sha256
```

`--algorithm` / `-a`  `crc32`, `md5`, `sha1`, `sha256`, `sha512`, `blake3`

チェックサム画面で検出された一覧を選び、検証を開始します。同じフォルダーの一覧では開いている書庫のみ、書庫内の一覧では一覧の位置を基準に記載されたファイルのみを検証します。一致しても配布元の信頼性は保証されません。

## 書庫の復元

7z と RAR は索引が読める場合に、サイズと CRC-32 が一致した暗号化されていない通常ファイルのみを出力します。ソリッド圧縮では破損が後続のファイルに影響することがあります。TAR は最初の破損までの構造のみを報告し、個別のチェックサムがないため出力しません。

`offset` = `null` (7z, RAR, TAR).

`-C` がなければ読み取り専用です。`-C` には既存のディレクトリを指定します。復元可能なファイルがある場合のみ新しい `Recovered` フォルダーを作ります。キャンセル時も書き込み済みのファイルは残ります。対象がない場合や書き込み失敗時は終了コード 1 です。成功時も各結果を確認してください。

`data.entries[]` — `offset`, `name`, `size`, `status` (`verified`, `unverified`, `failed`), `reason`, `output`.

`summary` — `verified`, `unverified`, `failed`, `exported`, `write_failed`.

[ZIP の復元](zip-safe-extraction.md)

`volumes` は既定で結合します。`--volume-size` で分割サイズを指定します。上限は 1024 巻、合計 24 GiB です。`-C` で既存フォルダーを指定し、`--source-password-stdin` でパスワードを読み取ります。同名の場合は別名で保存します。一括変換と `volumes` は同じ組を一度だけ処理します。

`add`, `delete`, `rename` (`--save-as`) 番号を除いた新しい名前を指定します。`--conflict overwrite` はコピー内の同名ファイルだけを置き換えます。既存の分割ファイルは上書きしません。 .001 から連続する同じサイズのファイルが 2 個以上必要です。最後だけは短くてもかまいません。元の分割サイズと対応する暗号化設定を保持します。すべての元ファイルを検証し、再構築した内容を展開して各分割ファイルを読み戻します。先頭のファイルは最後に公開し、既存の分割先には書き込みません。

## 項目の編集とパイプ

`rename` で同じディレクトリ内の名前を変更します。新しい名前にパスは含めません。`delete` は同じ階層の複数項目と選択したディレクトリの内容を削除します。編集可能な書庫で正確なパスか `--entry-id` を使用します。名前の衝突や検証失敗時は元の書庫を維持します。

```sh
xdzip rename sample.zip docs/notes.txt readme.txt
xdzip delete sample.zip docs/readme.txt
xdzip list sample.zip --include "*.txt" --exclude "temp/" --jsonl
```

`list`、`extract`、`convert` では `--include` と `--exclude` を繰り返し指定できます。大文字と小文字を区別し、除外を優先します。星印一つは名前内、二つは複数の階層に一致します。フィルター出力はファイルのみで、直接指定と併用できません。一致しなければ書き込みません。

`list`、`find`、`search`、`duplicates`、`test`、`analyze`、`extract` で `-` を指定すると標準入力を使用します。`create` と `add` は `--stdin-name` で名前を指定します。入力は最大 24 GiB で、一時領域が必要です。パスワードと標準入力を共有できません。`extract --stdout` は通常ファイル一つ、`create -` は `--format` が必要です。検証後にバイナリを出力し、診断は `stderr` に送ります。`--json` と併用できません。

```sh
xdzip create - --format zip --stdin-name data.bin < data.bin > data.zip
xdzip extract - data.bin --stdout < data.zip > restored.bin
xdzip batch jobs.jsonl --fail-fast
```

`list --jsonl` は各項目を一行で出力します。`batch` はファイルまたは標準入力から一行に一つの JSON 文字列配列を読み、シェルを使いません。各行は最大 1 MiB です。順番に個別に確定し、対話、入れ子、ストリームを占有するコマンドは禁止です。結果には `line` と `exit_code` が付きます。成功は 0、一部失敗は 1、キャンセルは 130 です。`--fail-fast` は最初の失敗コードを返します。

```jsonl
["list","data.zip","--include","*.bin"]
["test","data.zip"]
```
