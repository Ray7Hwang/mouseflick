# 從 StrokeIt 換到 MouseFlick

**為 Windows 10、11 準備的 StrokeIt 替代品：StrokeIt 的滑鼠手勢、動作和設定，原樣讀進來就能用。**

[English](STROKEIT.md) | [简体中文](STROKEIT.zh-CN.md) | 繁體中文

## 致敬 StrokeIt

在瀏覽器還沒有內建滑鼠手勢的年代，Windows 上就有了 **StrokeIt**：一個只有幾百 KB 的小程式，
按住右鍵，畫一筆，視窗就關了、網頁就回上一頁了、文字就複製好了。很多人每天畫的 StrokeIt
滑鼠手勢，早就成了手上的習慣，畫的時候連想都不用想。

StrokeIt 的最後一個版本是 0.9.7，支援 Windows 95 到 Windows 7，此後再也沒有更新。
MouseFlick 是我們寫給它的一封感謝信：同樣的想法，同樣的輕巧，用 Rust 為今天的
Windows 重新寫了一遍。它是開放原始碼，家裡和公司都免費使用，而且持續維護中。

## 原本的東西都能帶過來

| StrokeIt 裡 | MouseFlick 裡 |
|---|---|
| `.sxp` 匯出檔、`.cfg` 動作檔 | 「設定 → 設定檔 → 匯入」 |
| `STROKES.BIN`，包括自己訓練過的手勢 | 直接匯入，按 StrokeIt 原本的 3×3 網格編碼辨識 |
| 手勢名稱：`Up`、`Down-Right`、`/ Up`、`\ Down`、`C Reversed`、`WHEEL_UP`、`XBUTTON1_DOWN` | 名稱完全一樣，匯入的動作不用改 |
| 按鍵序列：`[CTRL_DOWN]c[CTRL_UP]` | 原樣認得，是組合鍵的顯示成 `Ctrl+C` |
| 依視窗類別、標題、檔名比對程式，支援 `*`、`?`、`!` | 同樣的寫法 |
| 停用手勢的程式 | 「在這個程式裡停用手勢」 |
| 外掛：keys、exec、win、multimon、msg、OSD、utilities、sicontrol | 每個都有對應的指令 |
| Lua 指令碼（專業版） | 沒有對應的，匯入時會列出來 |

不會悄悄弄丟東西：真正變更之前，匯入會先告訴你找到幾個動作、程式和手勢，有幾個步驟無法轉換。

## 四步搬過來

1. **儲存 StrokeIt 的設定。** 用 StrokeIt 內建的匯出功能，把動作和手勢存成 `.sxp` 檔；
   或是直接拿它資料夾裡的 `.cfg` 檔和 `STROKES.BIN`。
2. **結束 StrokeIt，並取消它的開機啟動。** 兩個程式同時盯著右鍵，會互相干擾。
3. **執行 MouseFlick**（[下載](https://github.com/Ray7Hwang/mouseflick/releases/latest)），
   按兩下系統匣圖示，選「設定 → 設定檔 → 匯入」。
4. **選「合併」或「取代」。** 「合併」：同名的動作換成匯入的，其他保留，包括 MouseFlick
   內建的手勢。「取代」：只留 StrokeIt 的動作和你的偏好設定。兩種方式都會把舊檔另存為
   `config.toml.bak`。

想讓一切和 StrokeIt 裡一模一樣，就選「取代」。還想要 MouseFlick 的視窗手勢，就選「合併」，
再到「手勢指令」裡看一遍：哪個手勢被用了兩次，一眼就看得出來，換給別的動作就好。

## 多出來的東西

- **不會消失。** 萬一手勢當掉，很小的看護程式會在一兩秒內把它叫回來；滑鼠掛鉤失效時也會自己接回來。
- **以系統管理員身分執行的程式**裡也能用手勢。
- **視窗按比例擺放**：1/3、1/2、2/3、3/4 螢幕，直立的螢幕也能用。
- **每支滑鼠記住自己的指標速度**，換滑鼠時自動套用。
- **現代的設定視窗**：淺色、深色，英文、簡體中文、繁體中文，每一步都能復原。
- **一個檔案，約 3 MB 記憶體**，不用安裝，沒有帳號，沒有遙測。

## 常見問題

**StrokeIt 還在更新嗎？**
它的最後一個版本是 0.9.7，支援 Windows 95 到 Windows 7。在 Windows 10、11 上也許還能啟動，但已經沒有為它們更新。

**MouseFlick 能在 Windows 11 上取代 StrokeIt 嗎？**
能。它支援 64 位元 Windows 10 和 11，讀得懂 StrokeIt 的檔案和手勢名稱，用法也一樣：按住右鍵，畫，放開。

**要重新學一套手勢嗎？**
不用。匯入 StrokeIt 的設定後，原本的滑鼠手勢照樣做原本的事。MouseFlick 內建的手勢只是起步用的，隨時可以改。

**右鍵還能正常用嗎？**
照常點按就好。要用右鍵拖曳時，按住 <kbd>Ctrl</kbd>。畫到一半想取消，停住不動一下。

**公司裡能免費使用嗎？**
能。MouseFlick 採用 MIT 授權，家裡、公司都免費。

**MouseFlick 是 StrokeIt 的作者做的嗎？**
不是。MouseFlick 是獨立專案，與 StrokeIt 及其作者沒有關聯，也沒有得到他們的認可。
這裡提到 StrokeIt，只是為了說明 MouseFlick 和它相容。
