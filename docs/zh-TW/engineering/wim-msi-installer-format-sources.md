<a name="xdzip-wimmsi-和安装程序格式的资料与许可"></a>
<a name="wimmsi-和安裝程式格式的資料與許可"></a>

# WIM、MSI 和安裝程式格式的參考資料與授權

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | 繁體中文 | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

本文介紹 WIM、MSI 和安裝程式格式的技術參考資料、授權限制，以及支援這些格式所需的條件。參考資料保留在 `build/toolchain/references` 或連結至公開規範，均非產品依賴。

<a name="xdzip-wim"></a>

## WIM

- 參考實作：`ebiggers/wimlib`，提交版本 `cd5e231c348c255ae5088873b5a66ee0eb96fa07`。
- 專案使用 GPLv3+，函式庫部分另有附帶條件的 LGPL-2.1+ 選擇。選擇 LGPL 的條件包括 `libntfs-3g` 等第三方依賴不得使最終組合必須遵循 GPL 條款。

單卷 WIM 依映像編號瀏覽，支援無壓縮和 32 KiB 分塊的 XPRESS、LZX。

**VHD, VHDX, GHO**

固定或動態基礎磁碟中的 FAT 和一般 NTFS 檔案。GHO 為實驗性支援，僅限單一分割區的磁區串流。

唯讀瀏覽與擷取，無須掛載。讀取 WIM 資源時核對 SHA-1。不支援 ESD、SWM、差異磁碟、需重播記錄的 VHDX、加密磁碟區、NTFS 壓縮、檔案層級 Ghost 與 GHS。掃描上限為 10 萬筆記錄、64 MiB 輸入，NTFS 主檔案表最多 48 MiB。

<a name="xdzip-compound-file-与-msi"></a>

## Compound File 與 MSI

- Microsoft [MS-CFB] 是主要公開規範：https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b 。該頁提供 PDF/DOCX 修訂版本與智慧財產權聲明，允許實作所述技術；專利授權仍受適用的 Microsoft 方案約束。
- 在解讀 MSI 內容之前，CFB 讀取器必須處理磁區和 FAT/DIFAT 配置、目錄紅黑樹遍歷、mini-stream 配置、串流大小限制及循環偵測。

獨立 CFB 中繼資料讀取器在技術上可行，目前已實作為 `xdzip-codec-cfb` 的唯讀部分。它會在公開儲存物件和串流記錄前驗證 CFB 3.0/4.0 標頭，包括 512 位元組和 4096 位元組的磁區基準、FAT/DIFAT 鏈、目錄樹、mini-stream 配置、串流大小限制和循環。只有不可變的中繼資料快照相符後，才能複製原始串流。MSI 資料表、內嵌 cabinet、自訂動作和轉換仍不在契約範圍內：不執行安裝程式、不解讀自訂動作、不安裝套件，也不回寫；`.msi` 副檔名不會授予執行權限。編解碼器和執行環境測試已自動化驗證測試樣本與執行行為。

<a name="xdzip-nsis-与其他-sfx"></a>

## NSIS 與其他 SFX

- NSIS 參考原始碼：`kichik/nsis`，提交版本 `a96303eae3115221471bb127fa916a13d8bf9ecd`。
- `COPYRIGHT` 記錄大部分原始碼和 zlib 壓縮模組使用 zlib/libpng 授權，bzip2 模組使用 bzip2 授權，LZMA 模組使用 Common Public License 1.0。
- NSIS 檔案是具有指令碼和內嵌資料行為的可執行安裝程式。解析器必須保持在執行邊界之外，限制標頭與資料範圍，並將壓縮方法與安裝程式行為分開。
- 公開原始碼定義了固定的 `firstheader` 記錄：`flags`、`0xDEADBEEF`、`NullsoftInstallSystem` 簽章字、`length_of_header` 和 `length_of_all_following_data`。XDZip 會靜態驗證此記錄，再解析支援的標頭及檔案記錄，全程不執行 PE 啟動程式碼。

XDZip 讀取標準 NSIS 3 Unicode 安裝程式中的一般檔案記錄，支援 Store、Deflate、NSIS BZip2 和 LZMA，也支援後三種方法的固實壓縮。讀取時核對實際位元組範圍及已有的安裝程式 CRC。NSIS Deflate 支援含或不含 `NLEN` 的未壓縮區塊。`$INSTDIR` 對應封存檔根目錄，`$EXEDIR`、`$TEMP` 和 `$PLUGINSDIR` 僅作為封存檔內的目錄名稱，不會展開為系統路徑。無法確定的路徑使用 `NSIS/entries` 下的編號名稱。重複的檔案指令各自保留為獨立項目。其他配置可顯示有界的 `NSIS/firstheader` 後設資料。靜態解壓的輸入預算為 64 MiB，解碼資料預算為 128 MiB。安裝程式程式碼和內部檔案均視為資料。可透過檔案選擇器或命令列開啟。

<a name="xdzip-准入门槛"></a>
<a name="准入門檻"></a>

## 納入支援的條件

1. 使用參考工具前，固定原始碼版本及授權文字的雜湊值。
2. 每個納入支援的容器和壓縮方法都必須有完整、可重新散布的測試樣本；只有標頭的樣本不足以驗證。
3. CFB、WIM、NSIS 解析必須獨立於 Qt，也不得依賴安裝程式、掛載、登錄或指令碼執行 API。
4. 只有在精確實體識別、重複項目、循環限制、累計輸入／工作／輸出限額、取消、來源變更與最終失敗測試通過後，才能新增執行環境、CLI 和桌面入口。
5. GPL/LGPL/CPL 參考元件須保留在 `build/toolchain`，除非另有依賴與授權決策明確改變產品政策。
