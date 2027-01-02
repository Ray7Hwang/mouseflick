<div align="center">

<img src="assets/icon.svg" alt="" width="96">

# MouseFlick

**Mouse gestures for Windows, small and steady.**<br>
A StrokeIt alternative for Windows 10 and 11 that reads your StrokeIt gestures as they are.

[![CI](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml/badge.svg)](https://github.com/Ray7Hwang/mouseflick/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Ray7Hwang/mouseflick)](https://github.com/Ray7Hwang/mouseflick/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

English | [繁體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md)

</div>

Hold the right mouse button, draw a line, let go: copy, paste, go back, undo,
put the window on half of the screen. It works in every program, and your hand
never leaves the mouse.

![Gestures that resize a window, undo and redo](docs/images/demo.gif)

## Why MouseFlick

- **It stays.** Should the gestures ever crash, a small guard process has them back
  within a second or two; a lost mouse hook is put back by itself.
- **You do not notice it.** About 3 MB of memory for the gestures and 2 MB for
  the guard; no CPU time to speak of, even while the mouse moves. The settings window
  is a process of its own and takes nothing when it is closed.
- **It reads your hand.** Tilted lines and scrawled letters are understood, and
  a stroke it is not sure of does nothing instead of something wrong.
- **It keeps to itself.** No account, no telemetry, no background updates. It
  goes online only when you press *Check for updates*.
- **One file.** No installer and nothing else to install. Written in Rust, with
  a [Slint](https://slint.dev) interface drawn by the CPU.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" alt="The overview: state, number of gestures, pointer speed, the gestures used most and a place to try one" width="735">
</picture>

## For StrokeIt users: a thank-you, and a new home

Before browsers had mouse gestures of their own, Windows had **StrokeIt**. A
program of a few hundred kilobytes, a stroke of the right button, and the window
closed, the page went back, the text was copied. Many of us still draw the same
StrokeIt mouse gestures every day without thinking about them.

StrokeIt's last version, 0.9.7, was made for Windows 95 through Windows 7, and it
has not been updated since. MouseFlick is our thank-you to it: the same idea and
the same light touch, written again in Rust for today's Windows, open source and
still being worked on. **Your StrokeIt setup comes with you:**

- **Import in one step.** *Settings → Settings file → Import* reads StrokeIt's
  `.sxp` exports, `.cfg` action files and its gesture library `STROKES.BIN`.
- **The same names.** Gestures are named as in StrokeIt (`Up`, `Down-Right`,
  `/ Up`, `C Reversed`, `WHEEL_UP`), so imported actions work unchanged.
- **The same recognition.** Shapes from `STROKES.BIN`, including those you
  trained yourself, are matched by StrokeIt's own 3×3 grid codes.
- **The same commands.** Key sequences such as `[CTRL_DOWN]c[CTRL_UP]`, window
  rules with `*` and `?`, and the built-in plugins (keys, exec, win, multimon,
  msg, OSD, utilities) all have their equivalents. What has none, such as Lua
  scripts, is listed when you import, never dropped without a word.
- **Free for everyone**, at home and at work, under the MIT license.

[Switching from StrokeIt](docs/STROKEIT.md) walks through it step by step and
answers the usual questions.

## Getting started

1. Download `MouseFlick.exe` from the
   [latest release](https://github.com/Ray7Hwang/mouseflick/releases/latest) and
   put it where it can stay, such as `C:\Program Files\MouseFlick`.
2. Start it. Windows asks once for administrator rights; with them, gestures also
   work in programs that run as administrator. From then on MouseFlick starts with
   Windows, without asking.
3. Hold the right button anywhere and draw.

The file is not signed, so Windows SmartScreen may warn about it: choose
*More info*, then *Run anyway*. The release page has its SHA-256 checksum.

You need 64-bit Windows 10 or 11. To update, quit MouseFlick from the tray menu and
replace the file. To remove it, untick *Start with Windows* in that menu, quit, and
delete the file and the `config` folder beside it.

## The gestures you start with

| Draw | Does | Draw | Does |
|---|---|---|---|
| ↑ | Copy | ↑ ← | Undo |
| ↓ | Paste | ↑ → | Redo |
| ← | Back | ↑ ↓ | Refresh |
| → | Forward | **S** | Save |
| ↗ | Maximize or restore | **C** | Close the window |
| ↙ | Minimize | **C**, from the bottom | Close the tab |
| ↖ | A third of the screen | ↙ ↗ | Show the desktop |
| ↘ | Two thirds of the screen | Wheel | Page up, page down |
| ↖ ↘ | Half of the screen | ↘ ↖ | Three quarters of the screen |

A window put on a part of the screen keeps its left side where it is and takes
the full height; on an upright screen it keeps its top and takes the full width.
It moves only if it would not fit on the screen. Turn on *Put 1/3, 1/2, 2/3 and
3/4 windows against the nearer side* in the settings to send it against the
nearer side instead. Hold <kbd>Ctrl</kbd> to use the right
button as usual for dragging. To cancel a gesture, stop moving for a moment.

## Make it yours

Double-click the tray icon for the settings. Each row of *Gesture actions* pairs a
gesture with a command: click either half to pick another from the gesture library or
the command library of everyday Windows things or your own commands, record a shortcut
by pressing it, or draw a gesture of your own. Everything can be undone, and gestures rest while the
settings are open.

- **Actions**: keys, text, programs and links, windows, mouse clicks, media keys,
  volume, messages, and several steps in a row.
- **Gestures**: eight directions and their combinations, all letters and digits,
  shapes of your own, the wheel and the other mouse buttons. A letter drawn from
  its other end is a gesture of its own.
- **Programs**: actions for one program only, and programs that are left alone.
- **Pointer speed**: remembered for every mouse, and set when you change mice.
- **Faster clicks**: if you like, links, buttons and menus answer when the button
  goes down, and Explorer's right-click menu is kept ready.
- **Coming from StrokeIt?** Import your `.sxp` or `.cfg` file and `STROKES.BIN`;
  see [Switching from StrokeIt](docs/STROKEIT.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/actions-dark.png">
  <img src="docs/images/actions-light.png" alt="The list of actions, each with its gesture and keys" width="735">
</picture>

## Building it yourself

With the [Rust toolchain](https://rustup.rs) and the Visual Studio Build Tools:

```sh
git clone https://github.com/Ray7Hwang/mouseflick
cd mouseflick
cargo build --release    # target/release/MouseFlick.exe
```

[ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how it works,
[CONTRIBUTING.md](CONTRIBUTING.md) how to help, and [SECURITY.md](SECURITY.md) how
to report a security problem.

## License

[MIT](LICENSE). The interface uses Slint under its
[Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

MouseFlick is an independent project, not affiliated with or endorsed by StrokeIt
or its authors. StrokeIt is named only to say what MouseFlick works with.
