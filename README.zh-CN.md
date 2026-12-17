<div align="center">

<img src="assets/icon.svg" alt="" width="96">

# MouseFlick

**轻巧、稳定的 Windows 鼠标手势。**

[![CI](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml/badge.svg)](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Ray7Hwang/mouseflick)](https://github.com/Ray7Hwang/mouseflick/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [繁體中文](README.zh-TW.md) | 简体中文

</div>

按住鼠标右键，画一笔，松开：复制、粘贴、后退、撤销，或者把窗口放到半个屏幕。
在每个程序里都能用，手不必离开鼠标。

![用手势调整窗口大小、撤销和重做](docs/images/demo.gif)

## 为什么用 MouseFlick

- **不会消失。** 万一手势崩溃，有一个很小的看护进程会在一两秒内重新启动它；
  鼠标钩子失效时也会自己接回来。
- **感觉不到它。** 手势约占 3 MB 内存，看护约 2 MB；鼠标一直动，CPU 也几乎没有负担。
  设置窗口是独立的进程，关掉就不占任何资源。
- **看得懂你的手。** 线画歪了、字母写得潦草也认得；没把握的时候什么都不做，
  不会乱执行。
- **不打扰、不收集。** 没有账号、没有遥测、不会在后台更新。只有点“检查更新”时
  才会联网。
- **只有一个文件。** 不用安装，也不用另外装别的东西。用 Rust 编写，界面用
  [Slint](https://slint.dev)，只靠 CPU 绘制。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" alt="概览：状态、手势次数、指针速度、最常用的手势，还有试画的地方" width="735">
</picture>

## 开始使用

1. 从[最新版本](https://github.com/Ray7Hwang/mouseflick/releases/latest)下载
   `MouseFlick.exe`，放在以后不会搬动的地方，例如 `C:\Program Files\MouseFlick`。
2. 运行它。Windows 会要求一次管理员权限；有了它，手势在以管理员身份运行的程序里也能用。
   之后 MouseFlick 会随 Windows 启动，不会再询问。
3. 在任何地方按住右键，画画看。

这个文件没有数字签名，Windows SmartScreen 可能会警告：请点“更多信息”，再点
“仍要运行”。发布页面附有 SHA-256 校验值。

需要 64 位的 Windows 10 或 11。要更新时，从托盘菜单退出 MouseFlick，再换掉文件。
要移除时，先在菜单里取消“开机启动”，退出程序，再删除文件和旁边的 `config` 文件夹。

## 默认的手势

| 画法 | 作用 | 画法 | 作用 |
|---|---|---|---|
| ↑ | 复制 | ↑ ← | 撤销 |
| ↓ | 粘贴 | ↑ → | 重做 |
| ← | 后退 | ↑ ↓ | 刷新 |
| → | 前进 | **S** | 保存 |
| ↗ | 最大化/还原 | **C** | 关闭窗口 |
| ↙ | 最小化 | **C**（从下面开始画） | 关闭标签页 |
| ↖ | 占屏幕 1/3 | ↙ ↗ | 显示桌面 |
| ↘ | 占屏幕 2/3 | 滚轮 | 向上、向下翻页 |
| ↖ ↘ | 占屏幕 1/2 | ↘ ↖ | 占屏幕 3/4 |

按比例摆放的窗口左边位置不动，只改宽度，上下铺满；竖着的屏幕是上边不动，左右铺满。放不下时才往回挪。在设置里打开“1/3、1/2、2/3、3/4 窗口自动靠边”，就改成靠向离它比较近的那一边。需要用右键
拖动时，按住 <kbd>Ctrl</kbd>，右键就照常使用。画到一半想取消，停住不动一下就行。

## 改成自己的

双击托盘图标就能打开设置。“手势指令”的每一行把一个手势配上一条指令：点左半边从
手势库里换手势，点右半边从指令库（Windows 常用功能和自己建的指令）里换指令，也可以按一次录下快捷
键，或者自己画一个手势。每一步都能撤销；设置窗口开着时，手势暂时不生效。

- **动作**：按键、文字、程序和链接、窗口、鼠标点击、媒体键、音量、消息，也可以连续
  做好几步。
- **手势**：八个方向和它们的组合、字母、自己画的形状、滚轮和其他鼠标按键。
- **程序**：只在某个程序里有效的动作，以及不使用手势的程序。
- **指针速度**：记住每一只鼠标的速度，换鼠标时自动应用。
- **以前用 StrokeIt？** 可以导入 `.sxp`、`.cfg` 文件和 `STROKES.BIN`。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/actions-dark.png">
  <img src="docs/images/actions-light.png" alt="动作列表，每个动作都有自己的手势和按键" width="735">
</picture>

## 自己编译

需要 [Rust 工具链](https://rustup.rs)和 Visual Studio Build Tools：

```sh
git clone https://github.com/Ray7Hwang/mouseflick
cd mouseflick
cargo build --release    # target/release/MouseFlick.exe
```

[ARCHITECTURE.md](docs/ARCHITECTURE.md) 说明工作方式，
[CONTRIBUTING.md](CONTRIBUTING.md) 说明如何参与，
[SECURITY.md](SECURITY.md) 说明如何报告安全问题（以上为英文）。

## 许可证

[MIT](LICENSE)。界面使用 Slint，依照其
[Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md) 授权。

MouseFlick 与 StrokeIt 没有关系。
