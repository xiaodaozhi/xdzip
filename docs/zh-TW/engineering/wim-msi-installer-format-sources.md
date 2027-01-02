<a name="xdzip-wimmsi-和安装程序格式的资料与许可"></a>
<a name="wimmsi-和安裝程式格式的資料與許可"></a>

# WIM、MSI 和安裝程式格式的參考資料與授權

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | 繁體中文 | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

本文介紹 WIM、MSI 和安裝程式格式的技術參考資料、授權限制，以及支援這些格式所需的條件。參考資料保留在 `build/toolchain/references` 或連結至公開規範，均非產品依賴。

<a name="xdzip-wim"></a>

## WIM

- 參考實作：`ebiggers/wimlib`，提交版本 `cd5e231c348c255ae5088873b5a66ee0eb96fa07`。
- 專案使用 GPLv3+，函式庫部分另有附帶條件的 LGPL-2.1+ 選擇。選擇 LGPL 的條件包括 `libntfs-3g` 等第三方依賴不得使最終組合必須遵循 GPL 條款。

支援 WIM、SWM 的無壓縮、32 KiB 分塊 XPRESS 和 LZX，以及 LZMS 和一或多個 LZMS 固實資源的 ESD。目錄可顯示映像名稱、架構和版本。桌面版先列出映像，選取映像後再載入目錄。根目錄搜尋和整包測試使用分頁索引，最多 8,388,608筆。大型索引需要私人暫存空間。

**VHD, VHDX, GHO**

支援固定、動態和差異 VHD/VHDX 中的 FAT、exFAT、NTFS（含 LZNT1）及正常卸載的 ext2、ext3 和 ext4。實驗性支援 GHO/GHS 磁區串流。支援 Ghost 11.5.1 單一或多個分割區中的 FAT 與 NTFS 檔案記錄，包括無壓縮、快速壓縮、高壓縮及 GHS 分卷。也可讀取已驗證配置的 Norton Ghost 2003 未加密 NTFS 檔案記錄。

將 `disk001.ghs` 或 `disk0001.ghs` 等分卷放在相同目錄，開啟首卷 `disk.gho`。FAT 短檔名優先使用 GBK，失敗時改用 CP437。屬性欄會顯示映像資訊。差異磁碟可使用 `disk.parent.vhdx`，或將 `XDZIP_VHD_PARENT` 設為同目錄的父磁碟檔名。否則最多檢查 1024 個同目錄候選檔案，僅接受識別碼唯一相符的父磁碟。VHD 規則相同，最多 1024 層。重播 VHDX 記錄只能擴充記憶體中的檢視。 亦可在問題診斷中選取其他目錄的父磁碟或指定絕對路徑。自動搜尋僅限同目錄，逐層核對識別碼。多層時可依序設定 `XDZIP_VHD_PARENTS`，用系統路徑清單分隔符號分隔。VHD 和 VHDX 按需展開目錄。部分檔案系統損毀時仍可讀取其他獨立分割區，請測試整個磁碟。

也可開啟相同目錄中帶編號的 GHS 或 SWM 分卷。若分卷已改名或位於不同目錄，請依序將首卷和所有分卷的絕對路徑寫入環境變數 `XDZIP_IMAGE_PARTS`，以系統路徑清單分隔符號隔開，再開啟清單中的首卷。讀取器會重新核對卷頭和順序。屬性欄可顯示磁碟區標籤和父磁碟數量。個別 FAT 或 NTFS 項目損壞時會顯示警告，仍可讀取獨立的正常檔案。支援的 Ghost NTFS 多資料流檔案會驗證所有已配置的資料流，只解壓縮未命名的主資料流。

輸入正確密碼即可直接讀取支援的 Ghost 11.5.1 FAT 和 NTFS 檔案記錄及 GHS 分卷，無須安裝 Ghost、WSL2 或建立中間 VHD。

其他配置可在 Linux 或安裝 WSL2 的 Windows 上透過問題診斷或下方指令碼使用合法授權的 DOS 版 Ghost 和 FreeDOS 1.3。請妥善保管未加密的 VHD。輸入合計達 4 GiB 時需要 NTFS-3G，含保留空間的暫存磁碟須小於 2 TiB。

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

以 `--size-mib` 指定磁碟或所選分割區的容量，單位為 MiB。若第 2 個分割區為 NTFS，可加上 `--partition 2 --partition-type ntfs` 單獨匯入。用 `--span` 依序指定分卷。請預留私人暫存空間，輸出目錄須可信且支援硬式連結。

VHD、VHDX 和 GHO 最多索引 8,388,608 筆記錄。各頁共用 4 GiB 暫存索引空間，每次掃描最多讀取 8 GiB 中繼資料。NTFS 分頁讀取主檔案表，限制有效記錄佔用的記憶體。複雜映像可能提早達到資源上限。批次選取仍有工作限制。讀取 WIM 資源時核對 SHA-1。無須掛載，不寫回映像。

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
