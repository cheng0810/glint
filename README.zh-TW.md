<img src="assets/icons/app-512.png" width="72" height="72" alt="Glint 圖示">

# Glint 微光

Windows 相片瀏覽器，支援 HEIC、資料夾瀏覽、裁切與照片調整。

[English](README.md) · **繁體中文**

![Glint 以單張畫布與圓角玻璃控制列顯示合成風景圖](assets/readme/viewer.png)

Glint 使用 Rust 與 Slint 開發，以啟動速度為第一優先，編輯所需資源按需初始化。專案持續開發中，準備日後開源，目前儲存庫維持 private。

## 功能

- **資料夾瀏覽**依檔案總管的檔名順序排列（`IMG_2` 在 `IMG_10` 之前），支援上一張／下一張。滑鼠移到視窗底部時，浮動縮圖列才會出現。
- **開啟單張圖片**可將支援的圖片拖進視窗，或從命令列傳入路徑，並繼續瀏覽同資料夾的其他照片。支援 JPEG、PNG、WebP、BMP、GIF、TIFF 與 HEIC／HEIF。
- **檢視照片**支援縮放、平移、符合視窗與 1:1 顯示，解碼時會套用 JPEG EXIF 方向。
- **裁切與調整**包含可移動的裁切框、比例選擇、旋轉、翻轉、亮度、對比與飽和度。
- **照片資訊**在底部顯示格式、尺寸與檔案大小。開啟資訊面板後，可查看檔名、路徑、修改時間與檔案提供的 EXIF 拍攝設定。
- **一體化視窗**：標題列由 Glint 自行繪製，與背景融為一體，保留最小化、最大化、關閉、拖曳、貼齊與調整大小；全螢幕時隱藏。
- **自動更新**：開啟的資料夾有檔案新增、刪除或改名時會自動反映，不需重新開啟；編輯中會等離開編輯器後才更新。
- **記住視窗**：下次開啟時回到上次的大小與位置，資料存在 `%LOCALAPPDATA%\Glint\window.txt`。
- **另存副本**可輸出 PNG 或高畫質 JPEG，支援復原／重做與最近 100 次操作紀錄。輸出必須使用新檔名，保留來源檔案。

<details>
<summary>查看編輯工具</summary>

![正方形裁切框、九宮格、四角控制點與比例選項](assets/readme/crop.png)

![照片旁的亮度、對比與飽和度調整控制](assets/readme/adjustments.png)

![按需開啟的檔案與拍攝資訊面板](assets/readme/info.png)

截圖皆取自實際執行中的程式，使用合成測試圖。目前應用程式介面為繁體中文。

</details>

## 免安裝版與安裝版

可在本機打包並提供協作者使用，儲存庫維持 private。

| 檔案 | 使用方式 |
| --- | --- |
| `Glint-<版本>-windows-x64-portable.zip` | 完整解壓縮後執行 `glint.exe`，保留旁邊的 `codecs/heif/` 目錄。 |
| `Glint-<版本>-windows-x64-setup.exe` | 安裝到目前的 Windows 使用者帳號，從開始功能表開啟；可選擇建立桌面捷徑。 |

兩種版本都包含 HEIC 支援，使用同一份執行檔。更新前請先關閉程式；安裝版會出現在「開啟檔案」與預設應用程式清單，但不會變更你的預設程式，可透過 Windows「設定 → 應用程式」解除安裝。目前為未簽章的開發版本。[打包、更新與驗證說明](docs/packaging.md)

## 建置與執行

目前已驗證的環境為 Windows 10 x64、Rust 1.99.1 與 GNU 工具鏈。需要 Windows Rust 工具鏈及對應的連結與資源編譯工具。MSVC 需要 Visual Studio C++ Build Tools 與 Windows SDK，GNU 需要 MinGW-w64，包含 `windres` 與 `ar`。詳細設定請見[開發指南](docs/development.md)。

```powershell
git clone https://github.com/cheng0810/glint.git
cd glint
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

目前 private 儲存庫需要協作者存取權限。不帶參數啟動後可選擇資料夾，也可以直接指定單張圖片。

要在本機產出兩種版本，安裝 Inno Setup 7 後執行 `.\package.cmd`。產物與 SHA-256 校驗檔會放在 `dist/<版本>/`，不會自動上傳或公開。

移動或打包程式時，請將產生的 `codecs/heif/` 目錄與 `glint.exe` 放在一起，其中包含 HEIC 解碼器、對應原始碼與授權聲明。解碼器會在首次開啟 HEIC／HEIF 時載入。[解碼器打包與重建說明](native/heif/README.md)

```powershell
.\target\release\glint.exe "C:\Pictures\photo.jpg"
```

## 操作

| 動作 | 輸入 |
| --- | --- |
| 開啟資料夾 | `Ctrl+O` |
| 上一張／下一張 | `←`／`→` |
| 第一張／最後一張 | `Home`／`End` |
| 顯示／隱藏照片資訊 | `I` 或資訊按鈕 |
| 複製照片 | `Ctrl+C` |
| 將照片移到資源回收筒 | `Delete`，接著開啟下一張 |
| 顯示縮圖列 | 將滑鼠移到視窗底部 |
| 全螢幕 | `F11`；看圖時也可按 `Esc` 離開 |
| 縮放 | 拉桿或滾輪連續縮放，`+`／`-` 切換常用倍率 |
| 指定倍率 | 點擊百分比選擇預設值，或輸入 2–1600% |
| 符合視窗 | **適合**、`0` 或雙擊畫布 |
| 1:1 顯示 | `1` 或 **100%** 預設值 |
| 平移 | 拖曳放大後的照片；裁切時按住 `Space` 拖曳 |
| 進入編輯器 | `Ctrl+E` |
| 套用／取消裁切 | `Enter`／`Esc` |
| 比較原圖 | 按住 **按住比較** 或 `B`，保留目前裁切與旋轉 |
| 復原／重做 | `Ctrl+Z`／`Ctrl+Y` |
| 另存編輯副本 | `Ctrl+S` |
| 退出編輯 | `Esc`，有未儲存變更時會確認 |

文字輸入欄保留一般文字編輯快捷鍵。瀏覽時按 `Esc` 可收起縮圖列，切換照片到資料夾首尾時會停止。非線性縮放拉桿涵蓋 2–1600%，拖曳時維持目前檢視的中心。滾輪縮放會在可平移範圍內固定游標下的照片細節。照片在完整顯示的方向上保持置中，只有超出畫布的方向能拖曳，並限制在圖片邊界內。縮小照片或放大視窗後，可完整顯示的方向會自動回到置中。

資訊面板提供複製路徑與開啟所在位置功能，並與編輯器共用右側區域。詳細 EXIF 只在開啟面板或編輯照片時讀取，縮圖則會使用 JPEG 內嵌的預覽圖；資料缺少或讀取失敗會顯示提示，照片仍可繼續瀏覽。

調整數值會在切換工具後保留。可拖曳拉桿或輸入數字，單獨重設每個項目；每次完成的拉桿拖曳可分別復原。

編輯面板分為 **構圖** 與 **調整**，可收合以放大畫布。整張照片的重設位於 **更多**。

## 目前限制

- 掃描選定資料夾的當層檔案。GIF 與動態 WebP 會在檢視時播放，編輯器與縮圖使用第一幀；影格合計超過 256 MiB 的動畫只顯示第一幀。TIFF 顯示第一頁。HEIC／HEIF 將主要 HEVC 影像解碼為 8 位元 RGBA。目前範圍尚未包含 RAW、HDR 增益圖與深度圖。
- 拍攝資訊讀取設有 64 MiB I/O 額度。EXIF 缺少或超過額度時，仍可查看基本檔案資訊。
- 介面目前使用繁體中文，英文 README 與應用程式介面語言分開維護。
- 編輯內容保留於本次編輯期間，離開前請另存 PNG／JPEG 副本以保留結果。目前尚未實作可重新開啟的專案檔格式。
- 內嵌色彩描述檔的照片會轉成 sRGB 顯示，超出 sRGB 的顏色會被裁切，廣色域螢幕也無法顯示這些顏色。CMYK 與灰階描述檔、無法使用的描述檔、標示為 HDR（PQ／HLG）的照片、使用不支援色彩代碼的 HEIF、描述檔超過解碼後影像約 1/32 的 TIFF，以及縮圖使用的 EXIF 小預覽，都依原始資料顯示。
- HEIC 支援內附 libheif 與 libde265 解碼器，不需安裝 Windows 擴充功能。HEVC 在部分國家可能受專利保護，Glint 的授權不涵蓋貢獻者以外第三方持有的專利。
- 輸出內容與畫面顯示相同，轉為 sRGB 且不含 ICC 描述檔。EXIF 的拍攝資訊、相機設定與 GPS 位置會保留，因此分享副本時會和原檔一樣透露位置。廠商私有資料（MakerNote）、內嵌預覽圖與 XMP 不保留。EXIF 超過 64 KiB 又存成 JPEG、EXIF 無法讀取，或 TIFF／WebP 超過 64 MiB 時，副本不含 EXIF，狀態列會提示。PNG 輸出保留透明度。
- 解碼上限為每邊 24,000 像素，解碼器配置與 RGBA 緩衝區各限制為 384 MiB。完整圖片副本與繪圖仍需要額外記憶體。

## 開發

```powershell
.\build.cmd test
.\build.cmd fmt-check
.\build.cmd gui-test
```

GUI 測試在獨立 Windows 桌面執行，每次建立新的 `.codex/tmp/gui/` 子目錄保存結果。測試使用獨立執行檔，保留平常使用的應用程式。單元測試涵蓋影像操作、編輯歷史、幾何、開啟流程與縮圖快取。

修改功能前，請閱讀[開發流程](docs/development.md)、[架構說明](docs/architecture.md)與[貢獻指南](CONTRIBUTING.md)。儲存庫也包含[圖示原始檔與匯出格式說明](assets/icons/README.md)。

## 授權與發佈狀態

Copyright (C) 2026 cheng0810。Glint 採用 [GNU 通用公共授權條款第 3 版（僅限此版本）](LICENSE)（`GPL-3.0-only`）。相依套件保留各自授權。Slint 依其 GPL-3.0-only 選項使用，vendored Slint 後端附有上游授權文件與[修補說明](vendor/i-slint-backend-winit/GLINT-PATCH.md)。目前儲存庫為 private，持續準備公開發佈。

安全回報、目前檢查結果與已記錄的防毒偵測事件，請見[安全政策](SECURITY.md)。兩種版本皆未簽章，Windows 或防毒軟體可能顯示警告。

版本標籤、發版檢查與 GitHub Release 的操作方式，請見[發版流程](docs/releases.md)。
