<div align="center">

<img src="assets/icon.svg" alt="" width="96">

# MouseFlick

**輕巧、穩定的 Windows 滑鼠手勢。**<br>
為 Windows 10、11 準備的 StrokeIt 替代品，StrokeIt 的滑鼠手勢原樣就能用。

[![CI](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml/badge.svg)](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Ray7Hwang/mouseflick)](https://github.com/Ray7Hwang/mouseflick/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | 繁體中文 | [简体中文](README.zh-CN.md)

</div>

按住滑鼠右鍵，畫一筆，放開：複製、貼上、上一頁、復原，或是把視窗放到半個螢幕。
在每個程式裡都能用，手不必離開滑鼠。

![用手勢調整視窗大小、復原和取消復原](docs/images/demo.gif)

## 為什麼用 MouseFlick

- **不會消失。** 萬一手勢當掉，有一個很小的看護程式會在一兩秒內重新啟動它；
  滑鼠掛鉤失效時也會自己接回來。
- **感覺不到它。** 手勢約占 3 MB 記憶體，看護約 2 MB；滑鼠一直動，CPU 也幾乎沒有負擔。
  設定視窗是獨立的程式，關掉就不占任何資源。
- **看得懂你的手。** 線畫歪了、字母寫得潦草也認得；沒把握的時候什麼都不做，
  不會亂執行。
- **不打擾、不蒐集。** 沒有帳號、沒有遙測、不會在背景更新。只有按下「檢查更新」時
  才會連線。
- **只有一個檔案。** 不用安裝，也不用另外裝別的東西。用 Rust 撰寫，介面用
  [Slint](https://slint.dev)，只靠 CPU 繪製。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" alt="總覽：狀態、手勢次數、指標速度、最常用的手勢，還有試畫的地方" width="735">
</picture>

## 致 StrokeIt 老用戶：一封感謝信，一個新家

在瀏覽器還沒有內建滑鼠手勢的年代，Windows 上就有了 **StrokeIt**。幾百 KB 的小程式，
按住右鍵畫一筆，視窗就關了、網頁就回上一頁了、文字就複製好了。很多人每天畫的 StrokeIt
滑鼠手勢，早就成了手上的習慣，畫的時候連想都不用想。

StrokeIt 的最後一個版本是 0.9.7，支援 Windows 95 到 Windows 7，此後再也沒有更新。
MouseFlick 是我們寫給它的一封感謝信：同樣的想法，同樣的輕巧，用 Rust 為今天的
Windows 重新寫了一遍，開放原始碼，而且持續維護中。**你在 StrokeIt 裡累積的一切都能帶過來：**

- **一步匯入。** 「設定 → 設定檔 → 匯入」，讀得懂 StrokeIt 的 `.sxp` 匯出檔、
  `.cfg` 動作檔和手勢庫 `STROKES.BIN`。
- **同樣的名稱。** 手勢名稱和 StrokeIt 一樣（`Up`、`Down-Right`、`/ Up`、`C Reversed`、
  `WHEEL_UP`），匯入的動作不用改。
- **同樣的辨識。** `STROKES.BIN` 裡的手勢，包括你自己訓練過的，都按 StrokeIt 原本的
  3×3 網格編碼來認。
- **同樣的指令。** `[CTRL_DOWN]c[CTRL_UP]` 這樣的按鍵序列、帶 `*` 和 `?` 的視窗規則、
  內建的外掛（keys、exec、win、multimon、msg、OSD、utilities）都有對應的指令。
  沒有對應的（例如 Lua 指令碼）匯入時會列出來，不會悄悄弄丟。
- **人人免費。** MIT 授權，家裡、公司都能用。

[從 StrokeIt 換到 MouseFlick](docs/STROKEIT.zh-TW.md) 有一步一步的做法和常見問題。

## 開始使用

1. 從[最新版本](https://github.com/Ray7Hwang/mouseflick/releases/latest)下載
   `MouseFlick.exe`，放在以後不會搬動的地方，例如 `C:\Program Files\MouseFlick`。
2. 執行它。Windows 會要求一次系統管理員權限；有了它，手勢在以系統管理員身分執行的
   程式裡也能用。之後 MouseFlick 會隨 Windows 啟動，不會再詢問。
3. 在任何地方按住右鍵，畫畫看。

這個檔案沒有數位簽章，Windows SmartScreen 可能會提出警告：請按「其他資訊」，再按
「仍要執行」。發行頁面附有 SHA-256 檢查碼。

需要 64 位元的 Windows 10 或 11。要更新時，從系統匣選單結束 MouseFlick，再換掉檔案。
要移除時，先在選單裡取消「開機啟動」，結束程式，再刪除檔案和旁邊的 `config` 資料夾。

## 預設的手勢

| 畫法 | 作用 | 畫法 | 作用 |
|---|---|---|---|
| ↑ | 複製 | ↑ ← | 復原 |
| ↓ | 貼上 | ↑ → | 取消復原 |
| ← | 上一頁 | ↑ ↓ | 重新整理 |
| → | 下一頁 | **S** | 儲存 |
| ↗ | 最大化／還原 | **C** | 關閉視窗 |
| ↙ | 最小化 | **C**（從下面開始畫） | 關閉分頁 |
| ↖ | 占螢幕 1/3 | ↙ ↗ | 顯示桌面 |
| ↘ | 占螢幕 2/3 | 滾輪 | 向上、向下翻頁 |
| ↖ ↘ | 占螢幕 1/2 | ↘ ↖ | 占螢幕 3/4 |

按比例擺放的視窗左邊位置不動，只改寬度，上下填滿；直立的螢幕是上邊不動，左右填滿。放不下時才往回移。在設定裡開啟「1/3、1/2、2/3、3/4 視窗自動靠邊」，就改成靠向離它比較近的那一邊。需要用右鍵
拖曳時，按住 <kbd>Ctrl</kbd>，右鍵就照常使用。畫到一半想取消，停住不動一下就好。

## 改成自己的

按兩下系統匣圖示就能開啟設定。「手勢指令」的每一列把一個手勢配上一條指令：點左半邊從
手勢庫裡換手勢，點右半邊從指令庫（Windows 常用功能和自己建的指令）裡換指令，也可以按一次錄下快捷
鍵，或者自己畫一個手勢。每一步都能復原；設定視窗開著時，手勢暫時不生效。

- **動作**：按鍵、文字、程式和連結、視窗、滑鼠點按、媒體鍵、音量、訊息，也可以連續
  做好幾步。
- **手勢**：八個方向和它們的組合、全部字母和數字、自己畫的形狀、滾輪和其他滑鼠按鍵。
  正著寫和反著寫是兩個不同的手勢。
- **程式**：只在某個程式裡有效的動作，以及不使用手勢的程式。
- **指標速度**：記住每一隻滑鼠的速度，換滑鼠時自動套用。
- **點擊更快**：可以讓連結、按鈕和選單在左鍵按下時就觸發，並讓檔案總管的右鍵選單
  隨時待命。預設關閉。
- **以前用 StrokeIt？** 可以匯入 `.sxp`、`.cfg` 檔案和 `STROKES.BIN`，
  詳見[從 StrokeIt 換到 MouseFlick](docs/STROKEIT.zh-TW.md)。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/actions-dark.png">
  <img src="docs/images/actions-light.png" alt="動作清單，每個動作都有自己的手勢和按鍵" width="735">
</picture>

## 自己編譯

需要 [Rust 工具鏈](https://rustup.rs)和 Visual Studio Build Tools：

```sh
git clone https://github.com/Ray7Hwang/mouseflick
cd mouseflick
cargo build --release    # target/release/MouseFlick.exe
```

[ARCHITECTURE.md](docs/ARCHITECTURE.md) 說明運作方式，
[CONTRIBUTING.md](CONTRIBUTING.md) 說明如何參與，
[SECURITY.md](SECURITY.md) 說明如何回報安全性問題（以上為英文）。

## 授權

[MIT](LICENSE)。介面使用 Slint，依其
[Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md) 授權。

MouseFlick 是獨立專案，與 StrokeIt 及其作者沒有關聯，也沒有得到他們的認可。
這裡提到 StrokeIt，只是為了說明 MouseFlick 和它相容。
