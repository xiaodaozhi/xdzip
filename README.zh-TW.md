<p align="center">
  <img src="design/assets/brand/xdzip-128.png" width="80" height="80" alt="xdzip 应用图标">
</p>

<h1 align="center">xdzip</h1>

<p align="center"><a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | 繁體中文 | <a href="README.ja-JP.md">日本語</a> | <a href="README.ko-KR.md">한국어</a> | <a href="README.fr-FR.md">Français</a> | <a href="README.de-DE.md">Deutsch</a> | <a href="README.es-ES.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.ru-RU.md">Русский</a></p>

<p align="center"><strong>打包與解壓，都簡單一點。</strong></p>

<p align="center">xdzip 是一款開源跨平臺壓縮檔管理工具。它使用 Rust 實現格式處理，無需依賴外部解壓程式；支援瀏覽和搜尋壓縮檔中的檔案、選擇性解壓，還可加密、分卷，或直接編輯受支援格式壓縮檔中的檔案。<br>支援 ZIP、7z、RAR、TAR、CAB、ISO/UDF 等格式，適用於 Windows、macOS 和 Linux。</p>

<p align="center">
  <a href="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml"><img src="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml/badge.svg?branch=main" alt="持续集成"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="Apache License 2.0"></a>
</p>

<p align="center">
  <a href="#xdzip-%E4%B8%8B%E8%BD%BD%E5%AE%89%E8%A3%85">下載安裝</a> / <a href="#xdzip-%E4%BD%BF%E7%94%A8-xdzip">使用 xdzip</a> / <a href="#xdzip-%E6%A0%BC%E5%BC%8F%E6%94%AF%E6%8C%81">格式支援</a> / <a href="#xdzip-%E4%BB%8E%E6%BA%90%E7%A0%81%E6%9E%84%E5%BB%BA">從原始碼構建</a> / <a href="docs/zh-TW/README.md">文件</a> / <a href="https://github.com/xiaodaozhi/xdzip/issues">意見回饋</a>
</p>

![xdzip 起始頁](docs/zh-TW/images/main-window.png)

<a name="xdzip-下载安装"></a>

## 下載安裝

Windows 11 x64 使用者可以在 Microsoft Store 搜尋 **XDZip**。如需直接下載安裝包或獨立命令列工具，請到 [GitHub 最新穩定版](https://github.com/xiaodaozhi/xdzip/releases/latest)選擇對應系統的檔案。

| 系統 | 支援範圍 | GitHub 下載包 |
| --- | --- | --- |
| Windows | 仍受維護的 Windows 11，x86_64 | 目前使用者安裝器 `setup.exe` 或便攜 `.zip` |
| macOS | macOS 14 及以上，Apple Silicon（arm64），v0.3.2 起支援 Intel（x86_64） | `.dmg`，或 `.app.zip` 應用包 |
| Linux | Ubuntu 24.04 LTS，x86_64，X11，glibc 2.39 及以上 | `.deb` 安裝包，或 `.tar.gz` 執行目錄 |

桌面包以 `xdzip-<版本>-` 開頭，獨立[命令列工具](#xdzip-%E5%91%BD%E4%BB%A4%E8%A1%8C)以 `xdzip-cli-<版本>-` 開頭。直接下載後可用釋出頁的 `SHA256SUMS` 核對檔案。GitHub 的 Windows 安裝器未簽名，macOS 包採用 ad-hoc 完整性簽名，未經過 Apple 公證。各安裝包的啟動方法和檔案關聯設定見[安裝指南](docs/zh-TW/user-guide/install.md)。

Microsoft Store 負責該渠道的更新，與 GitHub 獨立釋出。GitHub 版可在“關於 xdzip”中主動檢查更新。符合條件的 Windows 目前使用者安裝版、macOS“應用程式”中的副本及 Ubuntu DEB 安裝版可以在應用內安裝更新。便攜版請手動更新。詳見[設定與更新](docs/zh-TW/user-guide/settings-and-updates.md)與[支援政策](docs/zh-TW/engineering/support-policy.md)。

**版本說明**：本頁的功能說明基於目前原始碼，釋出包以對應版本的發行說明為準。原始碼構建屬於實驗性開發版本。

<a name="xdzip-使用-xdzip"></a>

## 使用 xdzip

開啟壓縮檔後可以瀏覽目錄、搜尋和排序，再選擇需要解壓的條目。升序和降序都將目錄排在檔案之前。介面提供列表和網格檢視、檔案屬性、淺色與深色主題，以及可調的字級和介面密度。可在設定中選擇十種介面語言。自動偵測優先使用支援的系統語言，否則使用美式英語。普通單檔案 ZIP／ZIP64 最多可索引一百萬條記錄供瀏覽。多數其他格式的上限更低，解壓、整包檢查和修改也各有獨立限制。詳見[使用者手冊](docs/zh-TW/user-guide/README.md)與[大歸檔索引](docs/zh-TW/engineering/large-index.md)。

- **內容預覽**：選取單一檔案時，可見的屬性卡會自動預覽支援的純文字、點陣影像或靜態 SVG。macOS 還支援 HEIC／HEIF。完整讀取並完成格式提供的校驗後顯示，可取消；格式、大小和解碼預算見[預覽說明](docs/zh-TW/engineering/content-preview.md)。
- **解壓和開啟**：選擇目標位置與重名策略，檢視進度並可請求取消。支援的文字和圖片預設在內建視窗開啟，可在設定中分別調整開啟方式。系統關聯程式會開啟經過驗證的暫存副本。
- **建立和修改**：可建立 ZIP、TAR、TAR.GZ、GZIP、BZip2、TAR.BZ2、Brotli、TAR.BR、XZ、TAR.XZ、LZ4、TAR.LZ4、Zstandard、TAR.ZST、LZH 和 7z，也能建立 UDF 1.02 / ISO9660/Joliet 資料映象。Windows x64 還可以建立 ZIP 自解壓包。支援對符合條件的普通單檔案壓縮檔新增、取代、移動、重新命名或刪除項目；也可從列表拖出檔案，或拖入檔案後確認新增。具體格式和限制見下表。
- **檢查**：可在背景測試整包，不寫出檔案。校驗範圍取決於格式。TAR、ISO、UDF 和複合檔案（MSI）等格式檢查結構與可讀性，沒有逐檔案內容校驗和。詳見[完整性檢查](docs/zh-TW/engineering/archive-checking.md)。
- **多個歸檔**：預設在新標籤頁開啟，也可設定為新視窗。同一登入會話共用應用程序和托盤，關閉瀏覽頁面後背景任務仍可從任務入口訪問。
- **檔案管理器操作。** Windows 11 安裝版可在“顯示更多選項”中使用經典選單，商店版還可以在現代選單中顯示。Ubuntu 透過已安裝的 Files（Nautilus）擴充套件提供操作。macOS 可在系統設定中啟用 Finder 擴充套件，或使用已登記的 Finder 服務。詳見[從檔案管理器解壓](docs/zh-TW/user-guide/extract.md#xdzip-%E4%BB%8E%E6%96%87%E4%BB%B6%E7%AE%A1%E7%90%86%E5%99%A8%E8%A7%A3%E5%8E%8B)。

建立或新增時會排除 `.DS_Store` 檔案及 `__MACOSX`、`_MACOSX` 目錄。解壓時執行路徑檢查、目標授權、重名處理和暫存，支援的格式還會校驗內容；特殊物件和連結的處理因格式與平臺而異，詳見[安全解壓契約](docs/zh-TW/engineering/zip-safe-extraction.md)。

<a name="xdzip-格式支持"></a>

## 格式支援

下表可用於確認 xdzip 能否開啟、建立或修改某類壓縮檔。“修改”指向已有壓縮檔新增、取代、移動、重新命名或刪除項目。能否讀取或檢查取決於實際內容、壓縮方法和條目型別。字尾只提供探測入口。詳細限制見[內建格式登記](docs/zh-TW/engineering/format-registry.md)與[完整性檢查指南](docs/zh-TW/user-guide/checks-and-tasks.md)。

| 格式 | 瀏覽、解壓和檢查 | 建立 | 修改 |
| --- | --- | --- | --- |
| ZIP 及 ZIPX、XPI、APK、IPA、CBZ 候選 | Store、Deflate、Deflate64、Shrink、Reduce、Implode、DCL Implode、PPMd、BZip2、LZMA、Zstandard、XZ，已准入 ZipCrypto, AES-128/192/256 和分卷配置 | 支援 ZIP，Store、Deflate、Zstandard、AES-256 和編號分卷 | 使用表列方法且符合條件的 ZIP/ZIPX 壓縮檔 |
| TAR、TAR.GZ（含 `.tgz`） | 支援普通檔案與目錄。TAR 的 GNU PAX 0.0、0.1、1.0 及舊 GNU 格式的 稀疏項目按邏輯檔案位元組讀取。Linux 和 macOS 可還原目標位於選取檔案及目錄內的 TAR 符號連結。 | 支援，TAR 僅打包 | 符合條件的普通單檔案包 |
| GZIP（`.gz`） | 一個邏輯檔案，可由串聯的 GZIP 成員組成。內部為 TAR 時按目錄樹瀏覽。 | 一個普通檔案，Deflate 0/1/6/9 | 不支援 |
| BZip2 | 在流與記憶體限制內讀取一個普通檔案 | 1/6/9 | 不支援 |
| 獨立 LZMA、Lzip v1 | 在流與記憶體限制內讀取一個普通檔案 | 不支援 | 不支援 |
| TAR.BZ2 | 支援普通檔案與目錄 | 1/6/9 | 符合條件的壓縮檔 |
| TAR.LZMA、TAR.LZ | 支援普通檔案與目錄 | 不支援 | 符合條件的壓縮檔 |
| XZ、TAR.XZ（含 `.txz`） | 宣告的校驗、LZMA2、Delta/BCJ 和串聯流 | LZMA2 1/6/9 級，XZ 僅一個普通檔案 | TAR.XZ |
| LZ4、TAR.LZ4 | 標準幀、獨立塊和關聯塊、串聯及宣告的校驗 | LZ4 1/6/9 級，普通 LZ4 僅一個普通檔案 | TAR.LZ4 |
| Zstandard、TAR.ZST（含 `.tzst`） | 標準幀、已准入視窗、Huffman/FSE、重複偏移及宣告的校驗 | Zstandard 1/6/9 級，普通 Zstandard 僅一個普通檔案 | TAR.ZST |
| 7z | 支援密碼、檔名加密、固實和編號分卷 | 支援加密、固實和編號分卷 | 符合條件的未加密、非分捲包 |
| DEB | 普通 ar 成員、control/data TAR 檢視，已准入 GZIP/XZ/Zstandard/BZip2/LZMA 配置 | 不支援 | 不支援 |
| LHA/LZH | 0–3 級頭部，Store、LH1–LH7、LZS/LZ5 及宣告 CRC | LH5 1/6/9 級，2 級頭部，普通檔案與目錄 | 具有第 2 級標頭及項目 CRC 且符合條件的壓縮檔 |
| [PMA](docs/zh-TW/engineering/pma-streams.md) | 0 級頭部 PM0/PM1/PM2，準確 CP/M 結構與宣告 CRC | 不支援 | 不支援 |
| [ARJ](docs/zh-TW/engineering/arj-streams.md) | Store 和方法 1–4，完整頭部校驗及成員 CRC-32, XOR | 不支援 | 不支援 |
| [ARC](docs/zh-TW/engineering/arc-streams.md) | 舊/新 Store 與方法 3–9，完整結構及成員 CRC-16 | 不支援 | 不支援 |
| [BH](docs/zh-TW/engineering/bh-containers.md) | `BH 05 07` 普通成員、方法 8 raw Deflate、準確長度與 CRC-32 | 不支援 | 不支援 |
| [ALZ](docs/zh-TW/engineering/ace-alz-egg-format-sources.md) | 單卷及字母編號分卷，支援 Store、原始 Deflate 和 ALZ 改造 BZip2，準確尺寸與 CRC-32, ZipCrypto | 不支援 | 不支援 |
| [EGG](docs/zh-TW/engineering/ace-alz-egg-format-sources.md) | EGG 支援非固實封存中的單區塊或多區塊 Store、原始 Deflate、BZip2、AZO 和 LZMA，含 ZipCrypto 及 AES-128／256、LEA-128／256。同一目錄的 EGG 分卷可從任一卷開啟，XDZip 依卷首中的 ID 組合。固實群組亦支援上述壓縮方式與密碼配置，各加密區段須使用相同密碼。 | 不支援 | 不支援 |
| [PEA](docs/zh-TW/engineering/disk-image-archive-format-sources.md) | PEA 1.x 單卷、UTF-8 名稱和 PCOMPRESS0–3。密碼支援 AES、Twofish 和 Serpent 的 128 位元與 256 位元 EAX，以及 AES-128 HMAC-SHA1。三重 EAX 亦支援 PBKDF2、scrypt 與混合金鑰衍生。 | 不支援 | 不支援 |
| [複合檔案（MSI）](docs/zh-TW/engineering/wim-msi-installer-format-sources.md#xdzip-compound-file-%E4%B8%8E-msi) | 瀏覽儲存目錄、提取原始資料流，檢查結構和可讀性 | 不支援 | 不支援 |
| [NSIS（`.exe`）](docs/zh-TW/engineering/wim-msi-installer-format-sources.md#xdzip-nsis-%E4%B8%8E%E5%85%B6%E4%BB%96-sfx) | 瀏覽、檢查和解壓受支援的 NSIS 3 Unicode 安裝程式中的一般檔案。 | 不支援 | 不支援 |
| ASAR | 儲存檔案與目錄、共享載荷區間及宣告的檔案/塊 SHA-256 | 不支援 | 不支援 |
| Z、TAR.Z（包括 `.taz`） | Unix compress LZW、9–16 位字典及已准入 CLEAR/對齊配置 | 不支援 | TAR.Z |
| Brotli、TAR.BR | 普通 RFC 7932 流，10–24 位視窗和全部靜態詞典變換 | 1/6/9 | TAR.BR |
| AES Crypt（`.aes`） | 0–3 版，開啟密碼、完整密文 HMAC 和逐版本長度規則 | 不支援 | 不支援 |
| UU/UUE、XXE | 傳統計數行與已准入 begin-base64 封裝，包括多成員 | 不支援 | 不支援 |
| RAR | 支援舊版、RAR5 和 RAR 7 格式擴充套件，包括密碼、固實及分卷 | 不支援 | 不支援 |
| [WIM](docs/zh-TW/engineering/wim-msi-installer-format-sources.md) | 支援 WIM、SWM 的無壓縮、32 KiB 分塊 XPRESS 和 LZX，以及 LZMS 和一或多個 LZMS 固實資源的 ESD。目錄可顯示映像名稱、架構和版本。桌面版先列出映像，選取映像後再載入目錄。根目錄搜尋和整包測試使用分頁索引，最多 8,388,608筆。大型索引需要私人暫存空間。 | 不支援 | 不支援 |
| VHD, VHDX, GHO | 支援固定、動態和差異 VHD/VHDX 中的 FAT、exFAT、NTFS（含 LZNT1）及正常卸載的 ext2、ext3 和 ext4。實驗性支援 GHO/GHS 磁區串流。支援 Ghost 11.5.1 單一或多個分割區中的 FAT 與 NTFS 檔案記錄，包括無壓縮、快速壓縮、高壓縮及 GHS 分卷。 輸入正確密碼即可直接讀取支援的 Ghost 11.5.1 FAT 和 NTFS 檔案記錄及 GHS 分卷，無須安裝 Ghost、WSL2 或建立中間 VHD。也可讀取已驗證配置的 Norton Ghost 2003 未加密 NTFS 檔案記錄。 | 不支援 | 不支援 |
| CAB | 支援 Store、MSZip、Quantum、LZX 和同目錄分卷 | 不支援 | 不支援 |
| ISO | 支援 ISO9660、Joliet 和 Rock Ridge | ISO9660 + Joliet 資料映像 | [XDZip ISO9660/Joliet](docs/zh-TW/engineering/iso-creation.md) |
| UDF | 支援 UDF | UDF 1.02 | 不支援 |
| ZIP SFX | 經校驗的 ZIP 自解壓包 | Windows x64，Store/Deflate，`.sfx.exe` | 不支援 |

- ZIP 讀取支援傳統 ZipCrypto 及 WinZip AES-128／192／256。加密涵蓋檔案內容，檔名仍可見。分卷讀取支援 `.zip.001` 及 PKZIP `.z01` 等命名，建立使用編號分卷。詳見[密碼解壓](docs/zh-TW/engineering/password-extraction.md)和[分卷開啟](docs/zh-TW/engineering/archive-opening.md)。
- ZIP 預設使用 Deflate。選擇 **ZIP (Zstandard)** 或指定 `--method zstd` 可使用方法 93，收件人需使用支援該方法的解壓縮工具。ZIP 自解壓縮僅支援 Store 和 Deflate。
- 獨立的 LZMA Alone 和 Lzip v1 為唯讀。LZMA 沒有內容總和檢查碼，檢查會驗證結構、大小與可讀性。副檔名、項目、記憶體上限和支援範圍見[單檔案流契約](docs/zh-TW/engineering/single-file-streams.md)。
- XZ 會執行各串流宣告的內容檢查。宣告 None 的串流只檢查結構與可讀性。ZIPX 可讀取表列方法，包括無損 WAV 的 WavPack 和支援重新啟動、裁剪的 PPMd I。修改 ZIP/ZIPX 時會保留未移除項目的原始壓縮資料及方法，新項目使用 Deflate。
- 修改 7z 時，保留和新增的檔案會分塊寫入新的壓縮檔。單一檔案上限為 8 GiB，每次工作累計上限為 20 GiB。使用同一密碼的 AES-256 ZIP（AE-2）與 7z 可在修改時保留加密設定。符合條件的編號分卷可將修改另存為新分卷組，原始分卷維持唯讀。詳見[歸檔修改](docs/zh-TW/engineering/archive-transfers.md)。
- RAR 和 CAB 為只讀格式。[ISO 建立](docs/zh-TW/engineering/iso-creation.md)支援普通檔案與目錄、單卷、單檔案小於 4 GiB，每個 Joliet 名稱分量最多 64 個 UCS-2 字元。只有符合 XDZip ISO9660/Joliet 資料配置的 ISO 映像可以修改。其他 ISO 映像及現有 UDF 映像維持唯讀。讀取映象不會掛載或執行內容。格式覆蓋和資源限制見 [RAR 契約](docs/zh-TW/engineering/rar-format-sources.md)和[格式後端契約](docs/zh-TW/engineering/native-codecs.md)。
- [自有 SFX 建立](docs/zh-TW/engineering/sfx-creation.md)生成可獨立執行的 Windows x64 ZIP 自解壓包，無需 Qt 或已安裝的 xdzip。支援選擇目標目錄、衝突處理與取消，絕不執行解壓出的檔案。不提供密碼、分卷和自動執行命令，普通 `.exe` 不參與檔案關聯。
- DEB 提供 `members/`、`control/`、`data/` 匯出檢視，全部提取包含原始成員和展開內容，不安裝軟體包、不執行指令碼。control 接受無壓縮、GZIP、XZ、Zstandard，data 另接受 BZip2、LZMA。檢查驗證容器可讀性和宣告的校驗，不代表軟體包認證，詳見 [DEB 契約](docs/zh-TW/engineering/deb-containers.md)。
- Z 和 TAR.Z 檢查結構與可讀性，格式沒有總和檢查碼。無法建立獨立的 Z 檔案或修復損壞的舊式串流。詳見[Unix compress 契約](docs/zh-TW/engineering/compress-streams.md)。
- UU/UUE 與 XXE 只檢查結構與可讀性，不提供校驗和。頭部路徑和許可權不直接授予輸出或執行能力；GNU 編碼檔名和多段修復不屬於已准入的[文字封裝配置](docs/zh-TW/engineering/text-envelopes.md)。
- 建立 LHA/LZH 時使用 LH5、第 2 級標頭及 UTF-8 名稱。舊版 Windows 工具仍可能依舊字碼頁顯示名稱。符合條件的第 2 級壓縮檔可以修改。讀取時先解碼舊名稱，再解讀分隔符號。解碼內容時會驗證已有的 CRC。沒有 CRC 的早期項目只檢查結構與可讀性。密碼、分卷和修復不在支援範圍內。PMA 採獨立的唯讀設定檔。詳見[LHA 契約](docs/zh-TW/engineering/lha-containers.md)。
- ARJ 為只讀格式，二進位制及舊文字成員均交付歸檔中 CRC 覆蓋的原始位元組，不按平臺轉換換行。分卷、恢復/安全配置、連結和特殊物件尚未准入。未知方法保持可見，並阻止整包檢查成功。
- ARC 維持唯讀。以 `xdzip test` 或 `xdzip extract` 的 `--password-stdin` 讀取使用 ASCII 密碼的 ARC Garble 項目。未提供密碼時依一般 ARC 驗證。 [ARC](docs/zh-TW/engineering/arc-streams.md)
- BH 僅支援讀取 `BH 05 07` 方法 8 的原始 Deflate 配置。未知方法、加密、目錄、分卷、尾部和自解壓字首不在範圍內。

- 瀏覽或提取只讀 ASAR 不啟動其中的應用。外接 `unpacked` 資料和宣告的連結可見但不支援提取，不授予相鄰目錄訪問或可執行許可權恢復能力。可選摘要檢查損壞，無摘要條目只提供結構與可讀性檢查，詳見 [ASAR 契約](docs/zh-TW/engineering/asar-containers.md)。
- 可透過檔案選擇器開啟受支援的 NSIS 安裝程式。XDZip 按壓縮檔資料讀取內部檔案，並驗證已有的安裝程式 CRC。
- 使用磁碟索引的 ZIP 支援完整測試，也可在工作限制內解壓縮選取的一般檔案。這類壓縮檔仍不支援修改。[大歸檔索引](docs/zh-TW/engineering/large-index.md)
- 普通 GZIP 及 XPI/APK/IPA/CBZ 候選遵循[單檔案流契約](docs/zh-TW/engineering/single-file-streams.md)。舊編碼檔名會嘗試識別，但短名稱或混合編碼無法保證唯一識別，詳見[檔名編碼](docs/zh-TW/engineering/filename-encoding.md)。

- AES Crypt 在釋出後設資料前必須提供開啟密碼並驗證完整密文認證碼。0–2 版的尾部長度模值未認證，擴充套件欄位不授予許可權。詳見 [AES Crypt 契約](docs/zh-TW/engineering/aescrypt-envelopes.md)。

- Brotli 和 TAR.BR 的弱辨識候選必須通過完整內容驗證，格式不提供總和檢查碼。Brotli 寫入器使用 64 KiB 視窗、未壓縮中繼區塊和向後參照，輸出可能變大。符合條件的 TAR.BR 可修改。共享字典和大視窗擴充不在支援的[Brotli 範圍](docs/zh-TW/engineering/brotli-streams.md)內。

<a name="xdzip-命令行"></a>

## 命令列

獨立 CLI 無需 Qt 或圖形會話，支援列舉、解壓、建立、新增和測試壓縮檔，以及 JSON 輸出。解開 `xdzip-cli-<版本>-` 下載包後，macOS 或 Linux 執行 `./bin/xdzip --help`，Windows PowerShell 執行 `.\bin\xdzip.exe --help`。保留可執行檔案旁的配套工作程序檔案。[命令列入門](docs/zh-TW/integration/README.md)提供使用示例及 PATH 設定方法。也可從原始碼構建：

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/cli.py build
python3 scripts/cli.py test
build/cli/bin/xdzip --help
build/cli/bin/xdzip list archive.zip --json
build/cli/bin/xdzip list archive.zip --include "*.txt" --jsonl
build/cli/bin/xdzip batch jobs.jsonl
build/cli/bin/xdzip volumes data.zip.002 -C output
build/cli/bin/xdzip volumes data.7z.001 -C output --volume-size 10MiB
build/cli/bin/xdzip recover damaged.zip --json
build/cli/bin/xdzip extract archive.zip -C output
```

Windows 使用 `python` 併為可執行檔案加 `.exe`。Linux 執行需要系統 OpenSSL 3 和證書，構建還需要 `libssl-dev` 和 `pkg-config`。密碼、非互動模式、退出碼、命令安裝及更新邊界見[命令列指南](docs/zh-TW/engineering/command-line.md)。

<a name="xdzip-从源码构建"></a>

## 從原始碼構建

桌面介面使用 Qt Quick/QML，透過薄 C++ 層連線 Rust 核心。格式、查詢和任務邏輯獨立於 Qt；7z、RAR、CAB、ISO、UDF 讀取與 7z 寫入使用隔離工作程序，ISO 建立在 Rust 宿主中執行。獨立 Windows 自解壓程式使用系統對話方塊，不依賴 Qt。

專案文件位於 `docs/`，供生成和檢查使用的視覺引數、術語及依賴清單位於 `specs/`，高保真設計原稿位於 `design/hifi/`。

準備 Python 3.10+、Git、CMake 3.24+、Ninja、rustup 和平臺編譯器／SDK，然後獲取原始碼並構建。如果已按上面的命令列步驟克隆，直接從 `prepare` 開始：

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/desktop.py prepare --install-rust --install-qt
python3 scripts/desktop.py doctor
python3 scripts/desktop.py build
python3 scripts/desktop.py test
```

Windows 使用 MSVC x64 開發環境；macOS 使用 Apple Silicon 原生終端及 Xcode Command Line Tools。預設 Qt 6.8.2 工具鏈位於 `build/toolchain/`。已有 Qt 時可指定 `--qt-prefix`。完整依賴、執行入口、打包及驗證步驟見[開發構建指南](docs/zh-TW/engineering/developer-build.md)。命令列和桌面構建使用各自的入口；桌面構建也包含私有 CLI，命令入口需顯式啟用。

開發包不等同於正式 Release。也可按需從 [Qt components 工作流](https://github.com/xiaodaozhi/xdzip/actions/workflows/qt-components.yml)的成功手動執行下載 Windows、Linux 開發工件；日常 CI 不自動生成開發包。

<a name="xdzip-文档与参与"></a>

## 文件與參與

| 需要了解 | 入口 |
| --- | --- |
| 桌面使用與指令碼整合 | [使用者手冊](docs/zh-TW/user-guide/README.md)、[命令列與整合](docs/zh-TW/integration/README.md) |
| 產品設計與實現 | [技術參考](docs/zh-TW/reference/README.md) |
| 隱私與資料處理 | [隱私政策](PRIVACY.zh-CN.md)、[Privacy Policy](PRIVACY.md) |
| 開發與貢獻 | [開發與貢獻指南](docs/zh-TW/contributing/README.md) |
| 版本變化和待辦 | [變更日誌](CHANGELOG.zh-TW.md)、[GitHub Issues](https://github.com/xiaodaozhi/xdzip/issues) |
| 貢獻 | [貢獻指南](CONTRIBUTING.zh-CN.md)、[行為規範](CODE_OF_CONDUCT.zh-CN.md) |
| 專案政策 | [專案治理](GOVERNANCE.zh-CN.md)、[安全政策](SECURITY.zh-CN.md) |

歡迎意見回饋問題或參與貢獻。報告缺陷時請提供版本或提交、系統與架構、復現步驟和實際結果；樣本請自行生成，避免包含敏感內容。安全問題請透過 [Report a vulnerability](https://github.com/xiaodaozhi/xdzip/security/advisories/new) 私下報告。

<a name="xdzip-许可证"></a>

## 許可證

專案原創內容採用 [Apache License 2.0](LICENSE)，版權宣告見 [COPYRIGHT](COPYRIGHT)。Qt、編解碼器、字型及其他依賴遵守各自許可證，來源和通知見[許可證文件](docs/zh-TW/engineering/licensing.md)。正式 Release 不提供單獨的對應原始碼壓縮檔，相關說明見[原始碼交付](docs/zh-TW/engineering/source-delivery.md)；這一政策不改變適用的原始碼、重連結和通知義務。每個發行候選仍須單獨複核，歷史記錄見 [#4](https://github.com/xiaodaozhi/xdzip/issues/4) 和 [#53](https://github.com/xiaodaozhi/xdzip/issues/53)。
