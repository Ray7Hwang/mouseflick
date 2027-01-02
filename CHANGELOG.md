# Changelog

What changed for users, newest first. Versions follow
[Semantic Versioning](https://semver.org).

## 1.2.0

- Links, buttons and menus can answer the moment the left button goes down,
  some 80 to 100 ms sooner: *Settings → Faster clicks*. Anything that can be
  dragged or selected still waits for the button to come up, and so does all
  of it while Alt is held. Windows with certain words in the title are left
  out, to begin with those of trading sites; the list is yours to change. Off
  unless you turn it on.
- Explorer's right-click menu can be kept ready. Apps that add to it are each
  started when it opens and ended half a minute later; kept loaded, they no
  longer hold it up. Also under *Faster clicks*, and off unless turned on.
- All letters and digits, `A` to `Z` and `0` to `9`, each as written and drawn
  from its other end: two gestures, as in StrokeIt. They are all in the gesture
  library now. `B`, `D`, `E`, `G`, `H`, `J`, `P`, `Q`, `R`, `X`, `Y`, `3`, `4`,
  `6`, `8` and `9` are new.
- A tall and narrow `W`, or `W Reversed`, is recognized. It used to do nothing.
- With a gesture library imported from StrokeIt, the settings window no
  longer names a `Z` as a `Z` drawn backwards, nor a `W` as an `M` drawn
  backwards.
- A `C` drawn in haste, flat or angular like a `<`, is taken for a `C`. So is
  `C Reversed`. A `/ Down - \ Down` of your own still wins where it is drawn
  cleanly.
- `Up` and `Down` have to be drawn straighter when the diagonal next to them is
  in use: from a lean of 16° on, not 22.5°, the stroke is the diagonal. Most
  that leaned further were meant to be one. *Strict* recognition is unchanged.
- A narrow `V` or `C` is recognized from an opening of 20.5° on, not 23°.
- Holding still cancels a gesture after half a second, not a quarter: most
  gestures lost that way were finished, with the button about to be let go.
  This is for new setups; yours is under *Settings*.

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
