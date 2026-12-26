<a name="xdzip-iso9660-与-joliet-创建"></a>

# 資料映像 (ISO / UDF)

[English](../../engineering/iso-creation.md) | [简体中文](../../zh-CN/engineering/iso-creation.md) | 繁體中文 | [日本語](../../ja-JP/engineering/iso-creation.md) | [한국어](../../ko-KR/engineering/iso-creation.md) | [Français](../../fr-FR/engineering/iso-creation.md) | [Deutsch](../../de-DE/engineering/iso-creation.md) | [Español](../../es-ES/engineering/iso-creation.md) | [Português (Brasil)](../../pt-BR/engineering/iso-creation.md) | [Русский](../../ru-RU/engineering/iso-creation.md)

首版寫入器建立單卷、不可啟動的資料映象，使用 2048 位元組扇區，同時寫入 ISO9660 主名稱空間和 Joliet 補充名稱空間。依據為 [ECMA-119 第五版](https://ecma-international.org/wp-content/uploads/ECMA-119_5th_edition_december_2024.pdf)，包括附錄 C 收錄的 Joliet 規範。不連結或啟動外部映象製作引擎。

僅准入普通檔案和顯式目錄。Joliet 使用大端 UCS-2，原樣保留名稱，每個元件最多 64 個字元。完整 Joliet 路徑按識別符號位元組、檔案版本和父目錄計數合計，最多 240 位元組。補充平面字元、`*`、`?`、`;`、不安全的相對路徑、重複路徑、缺少父目錄和檔案/目錄衝突在寫入前拒絕。主名稱空間使用確定且唯一的 ASCII 別名，不替換 Joliet 檢視中的原名。首版目錄層級限制為包含根目錄的八級，目錄數量最多 65535 個且包含根目錄，單檔案小於 4 GiB，映象總大小最多 20 GiB，規劃的後設資料最多 64 MiB。時間使用 UTC，限制在盤上可表示的範圍內。

寫入器先規劃兩套目錄樹和大小端路徑表，再流式寫入檔案內容。目錄記錄不能跨扇區，扇區用零填充，數值的大小端表示必須一致。凍結的輸入索引僅授予流訪問，不授予檔案系統路徑。取消、輸入縮短或增長、輸出錯誤和預算耗盡均終止編碼，只有宿主能夠釋出暫存檔案。

建立後重新開啟完整映象，按解碼後的 Joliet 名稱匹配記錄，不依賴列舉順序，並在最終提交前把解碼檔案位元組與凍結源逐位元組比較。這不同於任意 ISO 的結構檢查，ISO 不提供普通檔案校驗和。獨立讀取器必須驗證主名稱空間別名、準確的 Joliet 名稱和檔案位元組。

## UDF 1.02

UDF 1.02 單卷資料映像，單一檔案小於 4 GiB。名稱最多 127 個 UCS-2 字元，且 UTF-8 編碼不超過 255 位元組。不支援開機映像。UDF 使用單一實體分割區、2048 位元組磁區和 OSTA 壓縮 Unicode 編碼。僅接受一般檔案和目錄，目錄含根目錄最多八層，映像上限為 20 GiB。固定使用等級 0，不壓縮、不加密、不分割。

## ISO9660 / Joliet

只有符合 XDZip ISO9660/Joliet 資料配置的 ISO 映像可以修改。其他 ISO 映像及現有 UDF 映像維持唯讀。修改前，XDZip 會重建並比對兩套名稱、路徑表、時間戳記及填補區。含開機資訊、Rock Ridge、混合配置、附加資料或其他差異時，禁止改寫。主要命名空間的 ASCII 別名會重新產生。取代前會重新開啟暫存映像，逐項比對名稱及來源檔案的位元組。取消或驗證失敗時保留原映像。
