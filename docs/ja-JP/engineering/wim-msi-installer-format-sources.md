<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# WIM、MSI、インストーラー形式の資料とライセンス

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | 日本語 | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

このページでは、WIM、MSI、インストーラー形式の技術資料、ライセンス上の制限、および対応に必要な条件を説明します。参照資料は `build/toolchain/references` に置くか、公開仕様へのリンクとして扱います。いずれも製品の依存関係ではありません。

<a name="xdzip-wim"></a>

## WIM

- 参照実装：`ebiggers/wimlib`、コミット `cd5e231c348c255ae5088873b5a66ee0eb96fa07`。
- リポジトリはプロジェクトに GPLv3+ を提供し、ライブラリ部分には条件付きで LGPL-2.1+ も選択できます。LGPL を選ぶには、`libntfs-3g` などの第三者依存関係が GPL 条件を強制しないことが必要です。

WIM、SWM の無圧縮、32 KiB 単位の XPRESS/LZX、LZMS と、1 つ以上の LZMS ソリッドグループを持つ ESD に対応。イメージ名、アーキテクチャ、バージョンを表示できます。デスクトップではイメージを一覧表示し、選択したイメージのディレクトリを読み込みます。ルート検索と全体の検証では最大 8,388,608件のページ索引を使用します。大きな索引には専用の一時領域が必要です。

**VHD, VHDX, GHO**

固定、可変、差分 VHD/VHDX 内の FAT、exFAT、NTFS（LZNT1 を含む）、正常にアンマウントされた ext2、ext3、ext4 に対応。GHO/GHS セクターストリームは試験対応です。Ghost 11.5.1 の単一または複数のパーティションの FAT と NTFS のファイル記録に対応します。無圧縮、高速圧縮、高圧縮と GHS 分割を含みます。検証済みの Norton Ghost 2003 形式では、暗号化されていない NTFS ファイルレコードも読み取れます。

`disk001.ghs` または `disk0001.ghs` と同じ場所で `disk.gho` を開きます。FAT 短縮名は GBK、失敗時は CP437 で読み取ります。属性列にイメージ情報が表示されます。親ディスクは `disk.parent.vhdx` または `XDZIP_VHD_PARENT` に指定した同じフォルダーのファイル名で指定します。指定がなければ同じ場所で最大 1024 件を調べ、ID が一意に一致するものを使います。VHD も同様に最大 1024 層です。VHDX ログ再生による拡張はメモリ上の表示に限られます。 診断画面で別の場所の親ディスクを絶対パスで指定できます。自動検索は同じフォルダー内に限り、各 ID を検証します。複数の親はシステムのパス区切り文字で順に `XDZIP_VHD_PARENTS` に指定します。VHD と VHDX は必要に応じてディレクトリを読み込みます。一部のファイルシステムが壊れても他のパーティションを読める場合があります。全体をテストしてください。

先頭と同じフォルダーにある番号付きの GHS または SWM も開けます。名前や保存先を変更した場合は、すべての絶対パスを順番にシステムのパスリスト区切り文字で区切って `XDZIP_IMAGE_PARTS` に設定し、先頭のパスを開きます。ヘッダーと順序を再確認します。属性には取得可能なボリュームラベルと親ディスク数が表示されます。FAT または NTFS の一部の破損項目に警告が表示されても、独立した正常なファイルは読み取れます。対応する Ghost NTFS ファイルでは、割り当て済みの全ストリームを検証し、名前のない主ストリームのみを展開します。

正しいパスワードで、対応する Ghost 11.5.1 の FAT と NTFS ファイル記録および GHS 分割ファイルを直接読み取れます。Ghost、WSL2、中間 VHD は不要です。

その他の形式では Linux または WSL2 搭載 Windows の診断画面か以下のスクリプトで、ライセンスのある DOS 版 Ghost と FreeDOS 1.3 を使用できます。生成された VHD は暗号化されません。入力の合計が 4 GiB 以上なら NTFS-3G が必要です。予備領域を含む一時ディスクは 2 TiB 未満にしてください。

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

`--size-mib` にディスクまたはパーティションの容量を MiB で指定します。2 番目が NTFS の場合は `--partition 2 --partition-type ntfs` で個別に取り込みます。分割ファイルは `--span` で順番に指定します。専用の一時領域とハードリンクをサポートする信頼できる出力先が必要です。

VHD、VHDX、GHO は最大 8,388,608 件を索引化します。一時索引は合計 4 GiB、メタデータの読み取りはスキャンごとに 8 GiB までです。NTFS はマスターファイルテーブルをページ単位で読み、使用中の記録のメモリを制限します。複雑なイメージでは先に制限に達する場合があります。選択件数の上限は変わりません。WIM リソースは SHA-1 で検証します。マウントや書き戻しは行いません。

<a name="xdzip-compound-file-and-msi"></a>

## Compound File と MSI

- Microsoft [MS-CFB] が主要な公開仕様です：https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b 。このページは PDF/DOCX の改訂版と、記載技術の実装を認める知的財産権通知を公開しています。特許ライセンスには引き続き該当する Microsoft のプログラムが適用されます。
- CFB リーダーは MSI 固有の解釈より前に、セクターと FAT/DIFAT の割り当て、ディレクトリーの赤黒木の走査、ミニストリームの割り当て、ストリームサイズの上限、循環の検出を処理する必要があります。

独立した CFB メタデータリーダーは技術的に実現可能であり、現在は `xdzip-codec-cfb` の読み取り専用部分として実装されています。ストレージとストリームの行を公開する前に、512 バイトと 4096 バイトのセクター基準を含む CFB 3.0/4.0 ヘッダー、FAT/DIFAT チェーン、ディレクトリーツリー、ミニストリームの割り当て、ストリームサイズの上限、循環を検証します。生ストリームのコピーは、不変のメタデータスナップショットが一致した後にのみ可能です。MSI テーブル、埋め込み cabinet、カスタムアクション、変換は契約の対象外です。インストーラーの実行、カスタムアクションの解釈、パッケージのインストール、書き戻しはいずれも行わず、`.msi` 拡張子によって実行権限が付与されることもありません。テスト用データとランタイムの証拠はコーデックとランタイムのテストで自動化されています。

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS とその他の SFX

- NSIS 参照ソース：`kichik/nsis`、コミット `a96303eae3115221471bb127fa916a13d8bf9ecd`。
- `COPYRIGHT` には、大部分のソースと zlib コンプレッサーは zlib/libpng、bzip2 モジュールは bzip2、LZMA モジュールは Common Public License 1.0 と記載されています。
- NSIS ファイルはスクリプトと埋め込みデータを持つ実行可能なインストーラーです。パーサーは実行境界の外にとどまり、ヘッダーとデータの範囲を制限し、圧縮方式とインストーラーの動作を分離しなければなりません。
- 公開ソースは固定 `firstheader` レコードを定義しています。内容は `flags`、`0xDEADBEEF`、`NullsoftInstallSystem` の署名ワード、`length_of_header`、`length_of_all_following_data` です。XDZip は PE の起動コードを実行せずにこのレコードを検証し、対応するヘッダーとファイルレコードを解析します。

XDZip は標準の NSIS 3 Unicode インストーラー内の通常ファイルを読み取ります。Store、Deflate、NSIS BZip2、LZMA に対応し、後者 3 方式はソリッド形式も扱えます。実際のデータ範囲とインストーラーの CRC があればその値を検証します。NSIS Deflate では `NLEN` の有無にかかわらず非圧縮ブロックを読み取れます。`$INSTDIR` はアーカイブのルートに対応します。`$EXEDIR`、`$TEMP`、`$PLUGINSDIR` はアーカイブ内のフォルダー名として扱い、システムのパスには展開しません。解決できないパスには `NSIS/entries` 配下で番号付きの名前を割り当てます。重複するファイル命令は個別の項目として保持します。他の形式では、上限内の `NSIS/firstheader` メタデータを表示できます。静的な展開の上限は入力 64 MiB、展開データ 128 MiB です。インストーラーのコードと収録ファイルはデータとして扱います。ファイル選択ダイアログまたはコマンドラインから開けます。

<a name="xdzip-admission-gates"></a>

## 採用条件

1. 参照ツールを使用する前に、ソースのリビジョンとライセンス文のハッシュを固定します。
2. 採用するコンテナーと圧縮方式ごとに、再配布可能な完全なテストデータを作成します。ヘッダーだけのサンプルでは不十分です。
3. CFB/WIM/NSIS の解析は Qt およびインストール、マウント、レジストリー、スクリプト実行の API から独立させます。
4. 正確な物理 ID、重複項目、循環の上限、累積入力・処理・出力の制限、キャンセル、ソースの変更、最終的な失敗のテストに合格してから、ランタイム、CLI、デスクトップの入口を追加します。
5. GPL/LGPL/CPL の参照コンポーネントは、依存関係とライセンスについての別の決定が製品方針を明示的に変更しない限り、build/toolchain に残します。
