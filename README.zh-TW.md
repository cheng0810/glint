<p align="right">
    <a href="README.md">EN</a> | <strong>繁</strong>
</p>

<div align="center">
    <img src="assets/icons/app-512.png" width="120" height="120" alt="Glint 圖示">
    <h1>Glint 微光</h1>
</div>

<p align="center">
    <em>開得快、翻得順的 Windows 照片瀏覽器。</em>
</p>

<p align="center">
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=e5e9f0" alt="Windows 10 x64"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/HEIC-%E5%85%A7%E5%BB%BA%E6%94%AF%E6%8F%B4-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/HEIC-%E5%85%A7%E5%BB%BA%E6%94%AF%E6%8F%B4-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="內建 HEIC 支援"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Rust-Slint-4c566a?style=flat&amp;labelColor=3b4252&amp;logo=rust&amp;logoColor=eceff4"><img src="https://img.shields.io/badge/Rust-Slint-d8dee9?style=flat&amp;labelColor=e5e9f0&amp;logo=rust&amp;logoColor=2e3440" alt="使用 Rust 與 Slint 開發"></picture>
    <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="授權：GPL-3.0-only"></picture></a>
</p>

<p align="center">
    <a href="https://github.com/cheng0810/glint/releases/latest"><img src="assets/readme/download.zh.svg" height="48" alt="下載 Windows 版"></a>
</p>

<p align="center">
    <a href="docs/guide.zh-TW.md">使用指南</a> · <a href="https://github.com/cheng0810/glint/releases">更新內容</a>
</p>

<p align="center">
    <img src="assets/readme/viewer.zh.webp" alt="Glint 逐張翻看資料夾裡的風景照，下方是縮圖列">
</p>

<table align="center">
    <tr>
        <td align="center" width="33%"><h3>0.10 秒</h3>開啟 12 MB JPEG<br><sub><a href="#效能比較">Windows「相片」：0.75 秒</a></sub></td>
        <td align="center" width="33%"><h3>HEIC</h3>iPhone 照片直接開啟<br><sub>無須另外安裝解碼器</sub></td>
        <td align="center" width="33%"><h3>0</h3>廣告、帳號與追蹤<br><sub>免費且開放原始碼</sub></td>
    </tr>
</table>

Glint 是一款開源的 Windows 照片瀏覽器，以啟動速度和流暢瀏覽為設計重點，並內建編輯、標註與隱私遮蓋功能。

## 功能

- **快速啟動**：優先顯示照片，再載入其餘介面。
- **流暢瀏覽**：以方向鍵或縮圖列切換照片，也可輸入編號直接跳到指定照片，支援大型照片檔。
- **格式支援**：JPEG、PNG、WebP、GIF、BMP、TIFF 與 HEIC，無須另外安裝解碼器。
- **查看清晰度**：按住照片中央即以 100% 顯示，放開後恢復原狀。
- **編輯**：裁切、拉直，以及調整亮度、色彩與銳利度，不會變更原始檔案。
- **標註與遮蓋**：畫筆、箭頭與文字，並可用馬賽克、模糊或純色遮蓋敏感資訊。
- **比較與挑選**：並排比較兩張照片，也可選取多張，一次移動、複製、匯出或刪除。
- **縮小與轉檔**：單張或整個資料夾皆可處理，預設移除 GPS 位置。
- **隱私**：沒有廣告、帳號或追蹤，也不會上傳照片。只有檢查新版本時會連線，可在設定中關閉。
- **語言**：繁體中文、英文。

## 效能比較

<p align="center">
    <img src="assets/readme/opening.zh.webp" alt="並排開啟同一張照片：Glint 0.10 秒，Windows 相片 0.75 秒">
    <br>
    <sub>兩個程式各一次開啟的實際錄影，開啟同一張 12 MB 的 JPEG，未經加速或放慢。</sub>
</p>

從啟動程式到照片顯示在螢幕上的時間，為錄影之外另測八次的中位數，數值越低越好：

| 程式與版本 | 小型 JPEG（1.1 MB） | 大型 JPEG（12 MB） |
| --- | ---: | ---: |
| **Glint 1.5.0** | **103 ms** | **110 ms** |
| [JPEGView](https://github.com/sylikc/jpegview) 1.3.46 | 152 ms | 352 ms |
| [QuickView](https://github.com/justnullname/QuickView) 6.59.2.1 | 270 ms | 290 ms |
| [qView](https://github.com/jurplel/qView) 7.1 | 398 ms | 505 ms |
| [ImageGlass](https://github.com/d2phap/ImageGlass) 10.1.0.1221 | 475 ms | 479 ms |
| [PicView](https://github.com/Ruben2776/PicView) 5.3.1 | 539 ms | 641 ms |
| Windows「相片」 2026.11090.22001.0 | 784 ms | 797 ms |

- **大型 JPEG**：Glint 會先以接近螢幕的大小解碼，放大時才讀取完整照片。
- **測試環境**：Ryzen 5 5600X、32 GB 記憶體、GeForce RTX 4070、NVMe SSD、Windows 10 22H2，螢幕 2560 × 1440、縮放 125%。
- **測試日期**：2026-12-30。

記憶體用量、檔案大小與測量方式請參閱[效能文件](docs/performance.md#comparison-with-other-viewers)。

## 畫面

**標註與遮蓋**

![露營車照片加上文字和箭頭，車牌用馬賽克遮住，下方是一排筆](assets/readme/annotate.zh.webp)

遮蓋機密內容時，請使用大尺寸的馬賽克或純色。編輯後另存的副本會保留 GPS 位置；匯出副本則預設移除。

**調整亮度與色彩**

![茶園照片，右邊是明暗、顏色與銳利化的七個拉桿](assets/readme/adjust.zh.webp)

**並排比較**

![同一座山間湖泊的日出與日落並排顯示](assets/readme/compare.zh.webp)

**選取多張照片**

![六張選取的照片排成格狀，右上方可一次移動、複製、匯出或刪除](assets/readme/select.zh.webp)

## 安裝

系統需求：Windows 10 x64。從 [Releases](https://github.com/cheng0810/glint/releases/latest) 下載其中一種套件：

| 套件 | 使用方式 |
| --- | --- |
| **安裝版** `setup.exe` | 執行安裝程式。不會變更預設的照片應用程式，可從 Glint 的設定或 Windows 設定自行指定。 |
| **免安裝版** `portable.zip` | 完整解壓縮後執行 `glint.exe`。 |

目前的套件沒有數位簽章，Windows 可能會顯示警告。本文件對應 1.5.0 版。

## 鍵盤快速鍵

| 按鍵 | 功能 |
| --- | --- |
| `←` `→` | 上一張、下一張；按住可連續切換 |
| `Ctrl+G` | 跳到第幾張 |
| 滑鼠滾輪 | 縮放 |
| 按住照片中央 | 暫時以 100% 檢視 |
| `F11` | 全螢幕 |
| `R` | 旋轉照片 |
| `Space` | 選取照片 |
| `C` | 並排比較 |
| `Ctrl+E` | 編輯 |
| `Ctrl+S` | 匯出副本；編輯時為另存新檔 |
| `Delete` | 移到資源回收筒，`Ctrl+Z` 可復原 |

其他功能可從照片的右鍵選單開啟。完整的按鍵、功能與限制請參閱[使用指南](docs/guide.zh-TW.md)。

## 從原始碼建置

Glint 使用 Rust 與 Slint 開發。完成[開發環境設定](docs/development.md)後，執行：

```powershell
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

另請參閱[架構](docs/architecture.md)、[打包](docs/packaging.md)、[發版](docs/releases.md)、[貢獻指南](CONTRIBUTING.md)與[安全政策](SECURITY.md)。

## 授權

Copyright (C) 2026 cheng0810。Glint 採用 [GNU 通用公共授權條款第 3 版（僅限此版本）](LICENSE)（`GPL-3.0-only`），相依套件保留各自的授權。截圖中的照片[由 AI 產生](assets/readme/README.md)。
