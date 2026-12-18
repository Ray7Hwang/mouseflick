# Switching from StrokeIt to MouseFlick

**A StrokeIt alternative for Windows 10 and 11 that reads your StrokeIt
gestures, actions and settings as they are.**

English | [简体中文](STROKEIT.zh-CN.md) | [繁體中文](STROKEIT.zh-TW.md)

## A thank-you to StrokeIt

Before browsers had mouse gestures of their own, Windows had **StrokeIt**: a
program of a few hundred kilobytes that let you hold the right button, draw a
line, and have the window close, the page go back, the text be copied. Many of
us still draw the same StrokeIt mouse gestures every day without thinking about
them.

StrokeIt's last version, 0.9.7, was made for Windows 95 through Windows 7, and
it has not been updated since. MouseFlick is our thank-you to it: the same idea
and the same light touch, written again in Rust for today's Windows. It is open
source, free for home and work, and still being worked on.

## What comes with you

| In StrokeIt | In MouseFlick |
|---|---|
| `.sxp` exports, `.cfg` action files | *Settings → Settings file → Import* |
| `STROKES.BIN`, including gestures you trained | Imported; matched by StrokeIt's own 3×3 grid codes |
| Gesture names: `Up`, `Down-Right`, `/ Up`, `\ Down`, `C Reversed`, `WHEEL_UP`, `XBUTTON1_DOWN` | The same names, so imported actions work unchanged |
| Key sequences: `[CTRL_DOWN]c[CTRL_UP]` | Understood as they are, and shown as `Ctrl+C` where they are a chord |
| Programs matched by class, caption or file, with `*`, `?` and `!` | The same patterns |
| Programs where gestures are off | *No gestures in this program* |
| Plugins: keys, exec, win, multimon, msg, OSD, utilities, sicontrol | A command for each |
| Lua scripts (Professional) | No equivalent; listed when you import |

Nothing is dropped without a word: before anything is changed, the import tells
you how many actions, programs and gestures it found, and how many steps have no
equivalent.

## Moving over in four steps

1. **Save your StrokeIt setup.** Use StrokeIt's own export to write a `.sxp` file
   with your actions and gestures, or take the `.cfg` files and `STROKES.BIN`
   from its folder.
2. **Quit StrokeIt and take it out of start-up.** Two programs that both watch
   the right button get in each other's way.
3. **Start MouseFlick** ([download](https://github.com/Ray7Hwang/mouseflick/releases/latest)),
   double-click the tray icon, and choose *Settings → Settings file → Import*.
4. **Choose Merge or Replace.** *Merge* swaps in imported actions whose name
   matches one you have and keeps the rest, MouseFlick's starting gestures
   included. *Replace* keeps only your StrokeIt actions and your preferences.
   Either way the old file is kept as `config.toml.bak`.

If you want everything to behave exactly as it did in StrokeIt, choose
*Replace*. If you want MouseFlick's window gestures as well, choose *Merge* and
then look over *Gesture actions*: a gesture used twice is easy to spot there and
to give to another action.

## What is new

- **It stays.** A small guard brings the gestures back within a second or two
  should they ever crash, and a lost mouse hook is put back by itself.
- **Programs run as administrator** take gestures too.
- **Windows on a part of the screen**: a third, a half, two thirds or three
  quarters, on upright screens as well.
- **Pointer speed for each mouse**, set when you change mice.
- **A settings window for today**: light and dark, English and Chinese, every
  change can be undone.
- **One file, about 3 MB of memory**, no installer, no account, no telemetry.

## Questions

**Is StrokeIt still being developed?**
Its last release is 0.9.7, made for Windows 95 through Windows 7. It may still
start on Windows 10 and 11, but it is not updated for them.

**Is MouseFlick a StrokeIt replacement for Windows 11?**
Yes. It runs on 64-bit Windows 10 and 11, reads StrokeIt's files and gesture
names, and works the same way: hold the right button, draw, let go.

**Do I have to learn new gestures?**
No. Import your StrokeIt setup and your gestures do what they did. MouseFlick's
own starting gestures are only there until you change them.

**Can I use the right button normally?**
Click it as usual. To drag with it, hold <kbd>Ctrl</kbd>. To cancel a gesture,
stop moving for a moment.

**Is it free for work?**
Yes. MouseFlick is under the MIT license, at home and at work.

**Is MouseFlick made by the authors of StrokeIt?**
No. MouseFlick is an independent project and is not affiliated with or endorsed
by StrokeIt or its authors. StrokeIt is named only to say what MouseFlick works
with.
