# Changelog

What changed for users, newest first. Versions follow
[Semantic Versioning](https://semver.org).

## 1.1.1

- Giving a maximized window a share of the screen, or moving it, takes one
  step. It used to show up for a moment where it was before it was maximized,
  and flickered.

## 1.1.0

- A calmer settings window, laid out as before: rounder corners, a little
  depth in the background, and shades instead of edges around gestures,
  commands and keys.
- The mark of the page, row or choice you pick slides to its new place, and
  switches spring over.
- A window command named by what it does says so only once in the list.

## 1.0.1

- A computer that goes to sleep when its screen turns off (modern standby,
  as on most handhelds and many laptops) wakes again. While the screen was
  off, MouseFlick still checked on its mouse hook every ten seconds and might
  move the pointer by a pixel to test it, which could leave such a computer
  unable to wake. It now waits until the screen is back on, then puts the hook
  back.

## 1.0.0

The first public release.

- Gestures drawn with a mouse button held: lines in eight directions and their
  combinations, letters, shapes of your own, the wheel and other buttons.
- A gesture library and a command library of everyday Windows things
  (editing, windows, browser, system, media, programs). *Gesture actions* pair
  one gesture with one command: click either half of a row to change it in a
  drawer. Commands of your own can be made, changed and kept there without a
  gesture.
- Commands: keys, text, programs and links, windows (a third, half, two thirds
  or three quarters of the screen), the mouse, media, sound, messages. Several
  steps in one command.
- Actions for single programs, and programs that are left alone.
- A window put on a share of the screen keeps its left side and takes the
  full height; on a portrait screen, it keeps its top and takes the full width.
  A setting puts it against the nearer side instead.
- A smooth trail that follows the pointer, with a soft glow and a fine start,
  and the action's name beside it. Neither shows in screenshots or screen
  recordings, so a gesture that takes a screenshot leaves no trace in it; a
  setting lets them in, to record a demo.
- A settings window that shows how often you use what, lets you try gestures,
  record keys by pressing them, and undo everything. It opens at a
  golden-ratio size, then at the size you left it, and follows Windows' text
  size.
- The pointer speed, remembered for every mouse you plug in.
- Import from StrokeIt: `.sxp`, `.cfg` and `STROKES.BIN`.
- English, Traditional Chinese and Simplified Chinese; colours that follow
  Windows, or stay light or dark.
