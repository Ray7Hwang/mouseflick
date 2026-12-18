# 从 StrokeIt 换到 MouseFlick

**为 Windows 10、11 准备的 StrokeIt 替代品：StrokeIt 的鼠标手势、动作和设置，原样读进来就能用。**

[English](STROKEIT.md) | 简体中文 | [繁體中文](STROKEIT.zh-TW.md)

## 致敬 StrokeIt

在浏览器还没有自带鼠标手势的年代，Windows 上就有了 **StrokeIt**：一个只有几百 KB 的小程序，
按住右键，画一笔，窗口就关了、网页就后退了、文字就复制好了。很多人每天画的 StrokeIt
鼠标手势，早就成了手上的习惯，画的时候连想都不用想。

StrokeIt 的最后一个版本是 0.9.7，面向 Windows 95 到 Windows 7，此后再也没有更新。
MouseFlick 是我们写给它的一封感谢信：同样的想法，同样的轻巧，用 Rust 为今天的
Windows 重新写了一遍。它开源，家里和公司都免费用，而且一直在维护。

## 原来的东西都能带过来

| StrokeIt 里 | MouseFlick 里 |
|---|---|
| `.sxp` 导出文件、`.cfg` 动作文件 | “设置 → 配置文件 → 导入” |
| `STROKES.BIN`，包括自己训练过的手势 | 直接导入，按 StrokeIt 原本的 3×3 网格编码识别 |
| 手势名称：`Up`、`Down-Right`、`/ Up`、`\ Down`、`C Reversed`、`WHEEL_UP`、`XBUTTON1_DOWN` | 名称完全一样，导入的动作不用改 |
| 按键序列：`[CTRL_DOWN]c[CTRL_UP]` | 原样认得，是组合键的显示成 `Ctrl+C` |
| 按窗口类名、标题、文件名匹配程序，支持 `*`、`?`、`!` | 同样的写法 |
| 禁用手势的程序 | “在这个程序里停用手势” |
| 插件：keys、exec、win、multimon、msg、OSD、utilities、sicontrol | 每个都有对应的指令 |
| Lua 脚本（专业版） | 没有对应的，导入时会列出来 |

不会悄悄丢东西：真正改动之前，导入会先告诉你找到了多少个动作、程序和手势，有多少步没法转换。

## 四步搬过来

1. **保存 StrokeIt 的设置。** 用 StrokeIt 自带的导出功能，把动作和手势存成 `.sxp` 文件；
   或者直接拿它文件夹里的 `.cfg` 文件和 `STROKES.BIN`。
2. **退出 StrokeIt，并取消它的开机启动。** 两个程序同时盯着右键，会互相打架。
3. **运行 MouseFlick**（[下载](https://github.com/Ray7Hwang/mouseflick/releases/latest)），
   双击托盘图标，选“设置 → 配置文件 → 导入”。
4. **选“合并”或“替换”。** “合并”：同名的动作换成导入的，其他保留，包括 MouseFlick
   自带的手势。“替换”：只留 StrokeIt 的动作和你的偏好。两种方式都会把旧文件另存为
   `config.toml.bak`。

想让一切和 StrokeIt 里一模一样，就选“替换”。还想要 MouseFlick 的窗口手势，就选“合并”，
再去“手势指令”里看一遍：哪个手势被用了两次，一眼就能看出来，换给别的动作就行。

## 多出来的东西

- **不会消失。** 万一手势崩溃，很小的看护进程会在一两秒内把它拉起来；鼠标钩子失效时也会自己接回来。
- **以管理员身份运行的程序**里也能用手势。
- **窗口按比例摆放**：1/3、1/2、2/3、3/4 屏幕，竖着的屏幕也能用。
- **每只鼠标记住自己的指针速度**，换鼠标时自动套用。
- **现代的设置窗口**：浅色、深色，英文、简体中文、繁体中文，每一步都能撤销。
- **一个文件，约 3 MB 内存**，不用安装，没有账号，没有遥测。

## 常见问题

**StrokeIt 还在更新吗？**
它的最后一个版本是 0.9.7，面向 Windows 95 到 Windows 7。在 Windows 10、11 上也许还能启动，但已经没有为它们更新。

**MouseFlick 能在 Windows 11 上代替 StrokeIt 吗？**
能。它支持 64 位 Windows 10 和 11，读得懂 StrokeIt 的文件和手势名称，用法也一样：按住右键，画，松开。

**要重新学一套手势吗？**
不用。导入 StrokeIt 的设置后，原来的鼠标手势照样做原来的事。MouseFlick 自带的手势只是起步用的，随时可以改。

**右键还能正常用吗？**
照常点击就行。要用右键拖动时，按住 <kbd>Ctrl</kbd>。画到一半想取消，停住不动一下。

**公司里能免费用吗？**
能。MouseFlick 采用 MIT 许可证，家里、公司都免费。

**MouseFlick 是 StrokeIt 的作者做的吗？**
不是。MouseFlick 是独立项目，与 StrokeIt 及其作者没有关联，也没有得到他们的认可。
这里提到 StrokeIt，只是为了说明 MouseFlick 和它兼容。
