<p align="right">
    <a href="README.md">EN</a> | <strong>繁</strong>
</p>

<div align="center">
    <img src="assets/icons/app-512.png" width="120" height="120" alt="Glint 圖示">
    <h1>Glint 微光</h1>
</div>

<p align="center">
    <em>開得快、翻得順的 Windows 相片瀏覽器。</em>
</p>

<p align="center">
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=e5e9f0" alt="Windows 10 x64"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/HEIC-%E5%85%A7%E5%BB%BA%E6%94%AF%E6%8F%B4-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/HEIC-%E5%85%A7%E5%BB%BA%E6%94%AF%E6%8F%B4-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="內建 HEIC 支援"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Rust-Slint-4c566a?style=flat&amp;labelColor=3b4252&amp;logo=rust&amp;logoColor=eceff4"><img src="https://img.shields.io/badge/Rust-Slint-d8dee9?style=flat&amp;labelColor=e5e9f0&amp;logo=rust&amp;logoColor=2e3440" alt="使用 Rust 與 Slint 開發"></picture>
    <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="授權：GPL-3.0-only"></picture></a>
</p>

<p align="center">
    <img src="assets/readme/viewer.png" alt="Glint 以單張畫布與圓角玻璃控制列顯示合成風景圖">
</p>

Glint 支援 HEIC、資料夾瀏覽、裁切、照片調整與標註，使用 Rust 與 Slint 開發，以啟動速度為第一優先，編輯所需資源按需初始化。目前儲存庫維持 private，準備日後開源。

## 啟動速度

從啟動程式到照片出現在螢幕上的時間：

| 程式 | 1.1 MB 照片 | 12 MB 照片 | 記憶體 | ZIP |
| --- | ---: | ---: | ---: | ---: |
| **Glint** | **127 ms** | 265 ms | 389 MB | 10.5 MB |
| [QuickView](https://github.com/justnullname/QuickView) 6.59.2.1 | 241 ms | **260 ms** | 283 MB | **4.8 MB** |
| [JPEGView](https://github.com/sylikc/jpegview) 1.3.46 | 151 ms | 344 ms | **121 MB** | 9.0 MB |
| [ImageGlass](https://github.com/d2phap/ImageGlass) 10.1.0.1221 | 440 ms | 453 ms | 508 MB | 46.6 MB |
| [qView](https://github.com/jurplel/qView) 7.1 | 371 ms | 490 ms | 239 MB | 38.0 MB |
| [PicView](https://github.com/Ruben2776/PicView) 5.3.1 | 493 ms | 633 ms | 528 MB | 40.7 MB |
| Windows「相片」 | 749 ms | 775 ms | 328 MB | 內建 |

Glint 會先顯示照片，等顯示卡驅動載入後再顯示控制列。相差不到 20 ms 屬於計時誤差，所以大照片是 Glint 與 QuickView 平手。數字是在同一台電腦上重複啟動的中位數，測的是目前的原始碼，不是 1.1.0 發行版。記憶體為開啟 12 MB 照片時的用量。[測量方式](docs/performance.md#comparison-with-other-viewers)

## 功能

- **資料夾瀏覽**依檔案總管的檔名順序排列（`IMG_2` 在 `IMG_10` 之前），也可改成最新或最大的在前，支援上一張／下一張。滑鼠移到視窗底部時，浮動縮圖列才會出現。
- **開啟單張圖片**可將支援的圖片拖進視窗，或從命令列傳入路徑，並繼續瀏覽同資料夾的其他照片。支援 JPEG、PNG、WebP、BMP、GIF、TIFF 與 HEIC／HEIF。
- **檢視照片**支援縮放、平移、符合視窗與 1:1 顯示，放大後換張會停在同一個倍率與位置，方便比較細節，解碼時會套用 JPEG EXIF 方向。
- **快速翻閱大圖**：JPEG 還沒解碼完成時，先顯示相機存在檔案裡的小預覽圖，完整照片好了再換上。
- **旋轉照片**：按 `R` 即可轉正，不會更動檔案。資料夾開啟期間會記住方向，複製與編輯也會沿用。
- **裁切與調整**包含可移動的裁切框、比例選擇、旋轉、翻轉、±15° 拉直、亮度、對比、亮部、暗部、飽和度、色溫、銳利化，以及一鍵自動調整明暗。
- **同一組調整套用到多張照片**：標記的照片或整個資料夾，一次另存調整後的副本。
- **標註**：有鋼筆、麥克筆、螢光筆、鉛筆和橡皮擦，還有箭頭、方框、圓圈和自動遞增的編號，也能直接在照片上打字，並加上底色或外框。顏色可從調色盤選、自訂、輸入色碼，或從照片上取。
- **遮住個資**：用馬賽克、模糊或純色遮蓋，可框選或用筆刷塗抹，粗細自己調。
- **照片資訊**在底部顯示格式、尺寸與檔案大小。開啟資訊面板後，可查看檔名、路徑、修改時間與檔案提供的 EXIF 拍攝設定。
- **一體化視窗**：標題列由 Glint 自行繪製，與背景融為一體，保留最小化、最大化、關閉、拖曳、貼齊與調整大小；全螢幕時隱藏。
- **自動更新**：開啟的資料夾有檔案新增、刪除或改名時會自動反映，不需重新開啟；資料夾本身改名也會跟著更新。開著 USB 隨身碟裡的資料夾時，仍可安全移除。編輯中，或正在重新命名、複製、移動檔案時，會等結束後才更新。
- **記住視窗**：下次開啟時回到上次的大小與位置，資料存在 `%LOCALAPPDATA%\Glint\window.txt`，排序方式與設定存在同一資料夾的 `sort.txt` 與 `settings.txt`，標記存在 `marks` 資料夾。
- **整理檔案**：重新命名，或複製、移動到其他資料夾。複製與移動遇到同名檔案會自動加上編號，重新命名則會請你換一個名字，都不會覆蓋。
- **挑照片**：按 `Space` 標記要留的照片，關閉後仍會記住，看完一次複製到另一個資料夾，原檔不動。
- **並排比較**：按 `C` 把目前的照片固定在左邊，右邊繼續換張來比，兩邊同步縮放與平移。
- **繁體中文與英文介面**：預設跟隨 Windows，也可在設定裡指定。
- **幻燈片播放**：全螢幕每 2、4 或 8 秒自動換下一張，播放時螢幕不會自動關閉，播完最後一張會從頭開始。
- **交給其他程式**：從照片選單用其他程式開啟、設為桌布或列印。
- **分享較小的副本**：從右鍵選單輸出長邊 1600 或 2560 像素（或原尺寸）的 JPEG，預設移除 GPS 位置。也能一次處理所有標記的照片或整個資料夾，例如把 HEIC 轉成 JPEG。
- **另存副本**可輸出 PNG 或高畫質 JPEG，支援復原／重做與最近 100 次操作紀錄。輸出必須使用新檔名，保留來源檔案。

<details>
<summary>查看編輯工具</summary>

![正方形裁切框、九宮格、四角控制點與比例選項](assets/readme/crop.png)

![照片旁的明暗、顏色、銳利化與自動調整控制](assets/readme/adjustments.png)

![按需開啟的檔案與拍攝資訊面板](assets/readme/info.png)

截圖皆取自實際執行中的程式，使用合成測試圖。畫面為繁體中文介面。

</details>

## 免安裝版與安裝版

可在本機打包並提供協作者使用，儲存庫維持 private。

| 檔案 | 使用方式 |
| --- | --- |
| `Glint-<版本>-windows-x64-portable.zip` | 完整解壓縮後執行 `glint.exe`，保留旁邊的 `codecs/heif/` 目錄。 |
| `Glint-<版本>-windows-x64-setup.exe` | 安裝到目前的 Windows 使用者帳號，從開始功能表開啟；可選擇建立桌面捷徑。 |

兩種版本都包含 HEIC 支援，使用同一份執行檔。更新前請先關閉程式；安裝版會出現在「開啟檔案」與預設應用程式清單，但不會變更你的預設程式，可透過 Windows「設定 → 應用程式」解除安裝。目前兩種版本皆未簽章。[打包、更新與驗證說明](docs/packaging.md)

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
| 上一張／下一張 | `←`／`→`，按住可連續翻閱 |
| 第一張／最後一張 | `Home`／`End` |
| 顯示／隱藏照片資訊 | `I` 或資訊按鈕 |
| 向右／向左旋轉 | `R`／`Shift+R`，或旋轉按鈕（向右） |
| 依檔名、最新或最大排序 | 照片選單最下方的 **檔名**、**最新**、**最大**，下次開啟會沿用 |
| 開啟照片選單 | 在照片上按右鍵，或按 **⋯** 按鈕 |
| 分享較小的副本、批次縮小或轉檔 | `Ctrl+S` |
| 複製照片 | `Ctrl+C` |
| 列印 | `Ctrl+P` |
| 標記要留／取消標記 | `Space`，再按一次取消 |
| 複製所有標記的照片、清除標記 | 照片選單 |
| 重新命名 | `F2` |
| 複製或移動到資料夾 | 照片選單 |
| 將照片移到資源回收筒 | `Delete`，接著開啟下一張 |
| 復原刪除的照片 | `Ctrl+Z`，從最近刪除的開始，重新開啟資料夾或圖片前有效 |
| 顯示縮圖列 | 將滑鼠移到視窗底部 |
| 全螢幕 | `F11`；看圖時也可按 `Esc` 離開 |
| 設定 | `Ctrl+,`：語言、滾輪縮放或換張（換張時按住 `Ctrl` 滾動仍可縮放）、換張時是否保持縮放、幻燈片速度 |
| 並排比較 | `C` 將目前的照片固定在左邊；`←`／`→` 更換右邊，再按一次 `C` 改為固定右邊那張，`Esc` 結束 |
| 開始／停止幻燈片 | `F5`；播放中按 `Esc`、`Space` 或點一下也會停止，`←`／`→` 仍可換張 |
| 縮放 | 拉桿或滾輪連續縮放，`+`／`-` 切換常用倍率 |
| 指定倍率 | 點擊百分比選擇預設值，或輸入 2–1600% |
| 符合視窗 | **適合**、`0`，檢視時也可雙擊畫布 |
| 1:1 顯示 | `1` 或 **100%** 預設值 |
| 平移 | 拖曳放大後的照片；裁切或標註時按住 `Space` 拖曳 |
| 進入編輯器 | `Ctrl+E` |
| 套用／取消裁切 | `Enter`／`Esc` |
| 比較原圖 | 按住 **按住比較** 或 `B`，保留目前裁切與旋轉 |
| 在照片上打字 | 選 **文字** 後點照片；`Enter` 換行，`Esc` 或點別處完成 |
| 修改標註 | 點一下選取，再拖曳移動或拉控制點改大小、換樣式，或按 `Delete` 刪除。再點一次已選取的文字可修改內容 |
| 擦掉標註 | 選 **橡皮擦** 後點一下或拖過，會拿掉整個標註 |
| 復原／重做 | `Ctrl+Z`／`Ctrl+Y` |
| 另存編輯副本 | `Ctrl+S` |
| 退出編輯 | `Esc`（會先關閉調色盤或取消選取標註），有未儲存變更時會確認 |

文字輸入欄保留一般文字編輯快捷鍵。瀏覽時按 `Esc` 可收起縮圖列，切換照片到資料夾首尾時會停止。非線性縮放拉桿涵蓋 2–1600%，拖曳時維持目前檢視的中心。滾輪縮放會在可平移範圍內固定游標下的照片細節。照片在完整顯示的方向上保持置中，只有超出畫布的方向能拖曳，並限制在圖片邊界內。縮小照片或放大視窗後，可完整顯示的方向會自動回到置中。

資訊面板提供複製路徑與開啟所在位置功能。詳細 EXIF 只在開啟面板或編輯照片時讀取，縮圖則會使用 JPEG 內嵌的預覽圖；資料缺少或讀取失敗會顯示提示，照片仍可繼續瀏覽。

調整數值會在切換工具後保留。可拖曳拉桿或輸入數字，單獨重設每個項目；每次完成的拉桿拖曳可分別復原。

編輯器上方可切換 **構圖**、**調整** 與 **標註**。三頁都把工具放在照片下方，復原與另存的位置不變。選中的工具能調的項目在工具列上方，**調整** 的七個拉桿則一次全部顯示在照片右邊。每種標註工具會記住自己的顏色和大小，滑鼠停在工具上會顯示說明。**還原照片** 會拿掉整張照片的編輯。

**套用到其他照片** 只帶入明暗、顏色與銳利化，不含裁切、旋轉和標註，並在另一個資料夾另存 JPEG 副本，原檔不變。

## 目前限制

- 馬賽克顆粒太小或模糊太輕時，文字和臉可能還認得出來。請看預覽確認；必須保密的內容請用色塊。
- 檢視時旋轉只改變顯示方向。縮圖維持檔案原本的方向，重新開啟資料夾或圖片後就不再記住；要保留請另存編輯副本。
- 標記依資料夾路徑和檔名存在這台電腦。在 Glint 裡改照片檔名，或在 Glint 開著時改資料夾名稱，標記會保留；其他改名或搬移會遺失標記。新照片若和標記過的照片同名，也會視為已標記。
- 批次縮小或轉檔必須輸出到另一個資料夾。遇到同名檔案會加上編號，所以重做一次會多出一份。完成或取消之前，其他檔案操作、排序、幻燈片和編輯要等待，但可以繼續看照片。
- 「最新」依檔案修改時間排序，不是 EXIF 拍攝時間。依最新或最大排序時，檔案出現後又有變動（例如大檔還在複製），要等資料夾下次有檔案增減才會重新排位。
- 掃描選定資料夾的當層檔案。GIF 與動態 WebP 會在檢視時播放，編輯器與縮圖使用第一幀；影格合計超過 256 MiB 的動畫只顯示第一幀。TIFF 顯示第一頁。HEIC／HEIF 將主要 HEVC 影像解碼為 8 位元 RGBA。目前範圍尚未包含 RAW、HDR 增益圖與深度圖。
- 拍攝資訊讀取設有 64 MiB I/O 額度。EXIF 缺少或超過額度時，仍可查看基本檔案資訊。
- 編輯內容保留於本次編輯期間，離開前請另存 PNG／JPEG 副本以保留結果。目前尚未實作可重新開啟的專案檔格式。
- 內嵌色彩描述檔的照片會轉成 sRGB 顯示，超出 sRGB 的顏色會被裁切，廣色域螢幕也無法顯示這些顏色。CMYK 與灰階描述檔、無法使用的描述檔、標示為 HDR（PQ／HLG）的照片、使用不支援色彩代碼的 HEIF、描述檔超過解碼後影像約 1/32 的 TIFF，以及縮圖與載入期間使用的 EXIF 小預覽，都依原始資料顯示。
- HEIC 支援內附 libheif 與 libde265 解碼器，不需安裝 Windows 擴充功能。HEVC 在部分國家可能受專利保護，Glint 的授權不涵蓋貢獻者以外第三方持有的專利。
- 輸出內容與畫面顯示相同，轉為 sRGB 且不含 ICC 描述檔。EXIF 的拍攝資訊、相機設定與 GPS 位置會保留，因此編輯副本會和原檔一樣透露位置。分享較小的副本時預設移除位置，但會保留拍攝時間與相機資訊。廠商私有資料（MakerNote）、內嵌預覽圖與 XMP 不保留。EXIF 超過 64 KiB 又存成 JPEG、EXIF 無法讀取，或 TIFF／WebP 超過 64 MiB 時，副本不含 EXIF，狀態列會提示。PNG 輸出保留透明度。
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
