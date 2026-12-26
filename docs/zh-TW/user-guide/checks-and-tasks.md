<a name="xdzip-检查压缩包与管理任务"></a>

# 檢查壓縮檔與管理任務

[English](../../user-guide/checks-and-tasks.md) | [简体中文](../../zh-CN/user-guide/checks-and-tasks.md) | 繁體中文 | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../../ko-KR/user-guide/checks-and-tasks.md) | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../../de-DE/user-guide/checks-and-tasks.md) | [Español](../../es-ES/user-guide/checks-and-tasks.md) | [Português (Brasil)](../../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

<a name="xdzip-测试压缩包"></a>

## 測試壓縮檔

1. 開啟壓縮檔，在工具欄選擇“測試”。
2. 如有密碼提示，按需輸入後等待結果。檢查讀取符合條件的內容，不寫出解壓檔案。
3. 若檢查失敗，檢視顯示的原因和相關條目。部分格式支援校驗和或認證，另一些只檢查結構和可讀性。透過結果僅覆蓋該格式能驗證的內容。[完整性檢查規則](../engineering/archive-checking.md)

使用磁碟索引的 ZIP 支援完整測試，也可在工作限制內解壓縮選取的一般檔案。這類壓縮檔仍不支援修改。[大歸檔限制](../engineering/large-index.md)與[格式支援](../../../README.zh-TW.md#xdzip-%E6%A0%BC%E5%BC%8F%E6%94%AF%E6%8C%81)。

透過檔案選擇器或命令列開啟安裝程式後，可以瀏覽、檢查和解壓受支援的 NSIS 3 Unicode 安裝程式中的一般檔案。XDZip 不執行安裝程式。檢查時會驗證安裝程式已有的 CRC。如果只列出 [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#xdzip-nsis-%E4%B8%8E%E5%85%B6%E4%BB%96-sfx)，代表只辨識到標頭，無法解壓縮安裝檔案。

<a name="xdzip-进度取消与结果"></a>

## 進度、取消與結果

透過任務選單可以回到正在執行的操作或檢視結果。關閉壓縮檔標籤頁不會終止背景任務。出現密碼或重名視窗時，操作可能需要你的決定才能繼續。

在任務視窗選擇“取消”以請求停止，並等待最終狀態。已儲存檔案可能保留。展開結果詳情，區分已完成、已跳過和未完成的條目，再結合數量和原因決定重試範圍。清除已完成的歷史記錄只移除對應任務入口，磁碟中的檔案會保留。[任務視窗說明](../ux/task-windows.md)

從工作選單開啟排隊中的工作，可查看位置和等待原因，選擇「上移」或「下移」調整順序，也能在開始前取消。按下「暫停」後，工作會在下一個安全位置停下。選擇「繼續」或取消後，後續工作才能執行。只有總量已知且已測得足夠進度時，才會顯示預估剩餘時間。

## 重試解壓縮

解壓縮失敗或取消後，請保持壓縮檔開啟。在結果視窗按**重試**可繼續解壓縮到原位置，也可以先按**變更位置**。只處理未完成的項目，已寫入的檔案不會重新寫入或移動，已略過的項目仍會略過。批次解壓縮只重試失敗的壓縮檔。
