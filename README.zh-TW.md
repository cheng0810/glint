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
    <a href="https://github.com/cheng0810/glint/releases/latest"><img src="assets/readme/download.zh.svg" height="48" alt="下載 Windows 版"></a>
</p>

<p align="center">
    <a href="docs/guide.zh-TW.md">使用指南</a> · <a href="https://github.com/cheng0810/glint/releases">更新內容</a>
</p>

<p align="center">
    <img src="assets/readme/viewer.zh.webp" alt="Glint 逐張翻看資料夾裡的風景照，下方是縮圖列">
</p>

在照片上點兩下，Glint 幾乎馬上就打開，翻看同資料夾的其他照片也一樣快。想修一下、寫幾個字，或遮住不想給人看的地方，也都內建了。

## 可以做什麼

- **開得快**：照片會比按鈕更早出現，這是 Glint 最重視的事。
- **翻得順**：用方向鍵或縮圖切換，大照片也跟得上。
- **常見格式都能開**：JPEG、PNG、WebP、GIF、BMP、TIFF 和 iPhone 的 HEIC，不用另外安裝任何東西。
- **編輯**：裁切、拉直、調整明暗和顏色，原檔永遠不會被改到。
- **標註和遮蓋**：有各種筆、箭頭和文字，也能用馬賽克或模糊遮住車牌、臉和姓名。
- **挑照片**：兩張並排比較，標記想留的，再一次複製出來。
- **分享**：另存較小的副本，或把 HEIC 轉成 JPEG，單張或整個資料夾都可以，並移除 GPS 位置。
- **不碰你的隱私**：沒有廣告、不用註冊、不追蹤，也不會上傳你的照片。程式碼完全開源，任何人都能檢查。

介面有繁體中文和英文。

## 看看畫面

**標註，並遮住不想公開的地方**

![露營車照片加上文字和箭頭，車牌用馬賽克遮住，下方是一排筆](assets/readme/annotate.zh.webp)

一定要保密的內容，請用大顆的馬賽克或純色遮蓋。編輯後另存的副本會保留 GPS 位置，用分享功能才會移除。

**調整明暗和顏色**

![茶園照片，右邊是明暗、顏色與銳利化的七個拉桿](assets/readme/adjust.zh.webp)

**兩張並排比較**

![同一座山間湖泊的日出與日落並排顯示](assets/readme/compare.zh.webp)

## 開始使用

Glint 適用於 Windows 10 x64。請從 [Releases](https://github.com/cheng0810/glint/releases) 下載。這一頁介紹的是 1.2.0 版。

- **安裝版**：執行 `setup.exe` 檔案，不會更動你的預設看圖程式。可以從「開啟檔案」選 Glint，或到 Windows 設定把它設為預設。
- **免安裝版**：把整個 ZIP 解壓縮，再執行 `glint.exe`。

Glint 目前沒有程式簽章，Windows 可能會跳出警告。

## 常用按鍵

| 按鍵 | 功能 |
| --- | --- |
| `←` `→` | 上一張、下一張，按住可連續翻 |
| 滑鼠滾輪 | 縮放 |
| `F11` | 全螢幕 |
| `R` | 旋轉照片 |
| `Space` | 標記想留的照片 |
| `C` | 並排比較 |
| `Ctrl+E` | 編輯 |
| `Ctrl+S` | 分享較小的副本；編輯時為另存新檔 |
| `Delete` | 移到資源回收筒，`Ctrl+Z` 可復原 |

其他功能大多在照片上按右鍵就找得到。所有按鍵、功能和限制都在[使用指南](docs/guide.zh-TW.md)。

## 有多快？

從啟動程式到照片出現在螢幕上的時間：

| 程式 | 版本 | 小 JPEG（1.1 MB） | 大 JPEG（12 MB） |
| --- | --- | ---: | ---: |
| **Glint** | 1.2.0 | **123 ms** | **144 ms** |
| JPEGView | 1.3.46 | 150 ms | 339 ms |
| QuickView | 6.59.2.1 | 249 ms | 264 ms |
| qView | 7.1 | 333 ms | 473 ms |
| ImageGlass | 10.1.0.1221 | 439 ms | 444 ms |
| PicView | 5.3.1 | 481 ms | 610 ms |
| Windows「相片」 | 2026.11090.22001.0 | 793 ms | 780 ms |

每個數字都是八次啟動的中位數。Glint 開大型 JPEG 時會先讀到接近螢幕的大小，放大時才讀取完整照片。

測試電腦：Ryzen 5 5600X、32 GB 記憶體、GeForce RTX 4070、NVMe SSD、Windows 10 22H2，螢幕 2560 × 1440，縮放 125%。測試日期：2026-12-25。[記憶體、檔案大小與測量方式](docs/performance.md#comparison-with-other-viewers)

## 給開發者

Glint 使用 Rust 與 Slint 開發。[準備好工具](docs/development.md)後，用以下指令建置並執行：

```powershell
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

另請參閱[架構](docs/architecture.md)、[打包](docs/packaging.md)、[發版](docs/releases.md)、[貢獻指南](CONTRIBUTING.md)與[安全政策](SECURITY.md)。

## 授權

Copyright (C) 2026 cheng0810。Glint 採用 [GNU 通用公共授權條款第 3 版（僅限此版本）](LICENSE)（`GPL-3.0-only`），相依套件保留各自的授權。截圖中的照片[由 AI 產生](assets/readme/README.md)。
