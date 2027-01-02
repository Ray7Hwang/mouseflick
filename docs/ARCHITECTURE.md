# Architecture

MouseFlick runs all day on computers that people work on. Everything here
follows from that: it must not go away, must not be noticed, and must never
make the pointer stutter.

## One file, three processes

```mermaid
flowchart LR
    G["guard<br/>MouseFlick.exe"] -- "starts, and starts again" --> D["background program<br/>--daemon"]
    D -- "opens" --> S["settings window<br/>--settings"]
    S -- "writes" --> C[("config.toml")]
    C -- "watched by" --> D
    D -- "writes" --> U[("usage.toml<br/>mice.toml")]
    D -- "“something changed”" --> S
```

- The **guard** does nothing but wait. If the background program crashes, is
  killed or stops answering, the guard starts it again, after a second at first
  and more slowly if it keeps failing.
- The **background program** has the hook, the recognizer, the tray icon.
- The **settings window** is a process of its own: when it closes, all its
  memory is gone, and a fault in it cannot hurt gestures.

Every file has exactly one writer. Files are written to the side, flushed, and
moved into place, so a power cut leaves a whole file; of the config, the last good
version is kept beside it. The processes tell each other *that* something changed by a window
message, never *what*: they read the file. Nothing looks on a timer.

## The threads of the background program

```mermaid
flowchart LR
    W([Windows]) -- "mouse events" --> H["hook<br/>high priority"]
    H -- "fixed-size ring" --> R["gestures"]
    R -- "the action" --> A["actions"]
    R -- "points" --> P["paint"]
    K["keeper"] -. "looks after" .-> H
```

| thread | does |
|---|---|
| hook | decides in well under a millisecond whether an event is ours, and passes it on |
| gestures | turns events into a stroke and the stroke into an action |
| actions | runs the commands, which may take their time |
| paint | draws the trail, only the part that is new, and fades it out |
| pointer | when the pointer comes to rest, finds out whether it is on a button (for clicks on the press) |
| menus | holds on to the processes that add to Explorer's right-click menu, so that they stay |
| keeper | puts the hook back when Windows dropped it, reads the config, writes files |
| main | tray icon, session changes, shutdown |

Each sleeps until there is something to do. A panic in one is written to the log
and that thread starts over; the others do not notice.

Windows removes a low-level hook without a word when it was too slow once, and
stops calling it after some session switches. The keeper compares what the hook
saw with where the pointer is, and installs it again, on a new thread if the
old one is stuck.

## Clicks on the press

With *Faster clicks* on, the hook keeps the left button's press on a link, a
button or a menu, and the gesture thread makes the whole click at once. The hook
must not wait for another program, and “is this a button?” is a question to one.
So the pointer thread asks it ahead of time, whenever the pointer comes to rest,
and the hook only compares: the same spot, the same window, the same title. What
does not fit, or has no answer yet, is an ordinary click.

## Recognition

Only gestures that an action of this program is bound to are candidates. The
jerks at both ends of the stroke are cut off, and then it is compared in two
ways at once:

- **as lines**: how well its legs fit a sequence of the eight directions, such
  as `Up-Right`;
- **as a shape**: how closely it resembles a built-in letter or digit, or
  the samples you drew yourself, whatever its size.

A clear letter wins unless the lines fit cleanly, too; then only an
unmistakable one does. A stroke too rough for the gesture it resembles most is
nothing at all. It does not fall to the next best, because doing nothing is
better than doing something else.

*Strict* recognition asks for cleaner strokes than *relaxed*. All of it lives in
`mouseflick-core`, knows nothing of Windows, and is tested without a mouse.

## Unsafe code

All of it is in `mouseflick-win`, whose public functions are safe to call; the
other crates forbid it. (Slint generates some of its own inside
`mouseflick-ui`, in a module by itself.)

## The settings window

[Slint](https://slint.dev), drawn by the CPU: no graphics driver is loaded,
which is most of what a window costs in memory. `ui/*.slint` says how it looks.
`app.rs` holds the state and what controls do, and after every change `view.rs`
works out the whole picture again; `lists.rs` passes on only the rows that
differ. That keeps the code simple and still leaves the field you are typing in
alone.
