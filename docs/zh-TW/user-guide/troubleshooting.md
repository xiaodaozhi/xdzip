<a name="xdzip-xdzip-常见问题与排错"></a>

# XDZip 常見問題與排錯

[English](../../user-guide/troubleshooting.md) | [简体中文](../../zh-CN/user-guide/troubleshooting.md) | 繁體中文 | [日本語](../../ja-JP/user-guide/troubleshooting.md) | [한국어](../../ko-KR/user-guide/troubleshooting.md) | [Français](../../fr-FR/user-guide/troubleshooting.md) | [Deutsch](../../de-DE/user-guide/troubleshooting.md) | [Español](../../es-ES/user-guide/troubleshooting.md) | [Português (Brasil)](../../pt-BR/user-guide/troubleshooting.md) | [Русский](../../ru-RU/user-guide/troubleshooting.md)

| 遇到的問題 | 可以怎麼處理 |
| --- | --- |
| 壓縮檔修復 | 開啟可能損毀的 ZIP 時，若出現修復提示，按一下 **嘗試修復** 即可掃描目前的檔案。取消後仍可查看原本的錯誤。在起始頁選擇 **壓縮檔修復**，選擇或拖入一個損壞的 ZIP 檔案。檢視掃描結果後，按下復原按鈕並選擇儲存位置。只有通過驗證的檔案會儲存到新資料夾，重名檔案會自動編號。可直接開啟該資料夾。原始壓縮檔保持不變，不會產生新的壓縮檔。 |
| 壓縮檔無法開啟 | 核對[格式支援](../../../README.zh-TW.md#xdzip-%E6%A0%BC%E5%BC%8F%E6%94%AF%E6%8C%81)、壓縮或加密方式及完整卷組。若來源不可訪問，請保留原名，將歸檔及所有分卷複製到可訪問的本地目錄後重新開啟。 |
| 檔名亂碼或無法寫出 | 確認能否用 UTF-8 檔名重新打包。XDZip 可嘗試識別部分舊編碼，短檔名或混合編碼有一定限制。只提取可以安全對映的條目。[檔名處理](../engineering/filename-encoding.md) |
| 屬性可見，檔案無法預覽 | 核對檔案型別、尺寸、平臺和編碼。預覽與提取有各自的限制。[預覽限制](../engineering/content-preview.md) |
| 輸出目標被拒絕或任務只完成一部分 | 改選可寫的私有目錄，檢查重名與不支援的條目，重試前核對任務結果。[解壓檔案](extract.md) |
| 操作期間原始檔被替換 | 開啟新的副本並重新選擇條目。XDZip 在寫入前會重新檢查來源。 |
| Explorer、Finder 或 Files 沒有出現操作入口 | 核對安裝渠道及擴充套件是否已啟用。Windows 11 的經典選單位於“顯示更多選項”。macOS 可在系統設定中啟用 Finder 擴充套件，或使用已登記的服務。也可直接在 XDZip 中開啟歸檔。[從檔案管理器解壓](extract.md#xdzip-%E4%BB%8E%E6%96%87%E4%BB%B6%E7%AE%A1%E7%90%86%E5%99%A8%E8%A7%A3%E5%8E%8B) |
| 大型 ZIP 無法修改 | 使用磁碟索引的 ZIP 支援完整測試，也可在工作限制內解壓縮選取的一般檔案。這類壓縮檔仍不支援修改。[大歸檔限制](../engineering/large-index.md) |
| 更新或安裝失敗 | 核對目前版本和發行渠道。手動下載時先校驗檔案，再按平臺安裝步驟處理。[更新恢復](settings-and-updates.md) |

意見回饋問題時，請提供“關於 xdzip”中的版本和構建號、系統與架構、壓縮格式和操作、復現步驟，以及預期和實際結果。儘量使用自制小樣本，分享前移除密碼和私人路徑。[意見回饋問題](https://github.com/xiaodaozhi/xdzip/issues/new/choose)
