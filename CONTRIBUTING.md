# Contributing

Bug reports, ideas, translations and code are all welcome, in English,
繁體中文 or 简体中文. For anything bigger than a fix, please open an issue first,
so that nobody works for nothing.

## Building

You need Windows 10 or 11, the [stable Rust toolchain](https://rustup.rs) and
the *Desktop development with C++* workload of the Visual Studio Build Tools.

```sh
cargo build --release          # target/release/MouseFlick.exe
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

To work on the settings window alone, without the background program or
administrator rights, over a config in any folder:

```sh
cargo run -p mouseflick-ui --example settings -- path/to/folder en
```

To drive the whole program from a script, which needs simulated mouse input to
count, build it with `--features accept-injected`. `MouseFlick.exe --quit` ends
the running one, so that its file can be replaced.

## How the code is laid out

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the picture. In short:

| crate | is |
|---|---|
| `mouseflick-core` | everything that needs no operating system: gestures, config, recognition |
| `mouseflick-win` | the Windows side, with *all* the unsafe code, behind safe functions |
| `mouseflick-ui` | the settings window, in [Slint](https://slint.dev) |
| `mouseflick` | the program: which threads there are and what they do |

## What to keep in mind

- **The hook must never wait.** Windows drops a mouse hook that is slow, and
  until then the pointer stutters. The hook only decides and passes on; the
  rest happens on other threads.
- **Nothing runs on a timer while nothing happens**, apart from two slow health
  checks. MouseFlick runs all day; its idle cost is zero, and should stay so.
- **Recognition does not change by accident.** People's hands have learned it.
  If a change means that a stroke is read differently, say so in the pull
  request and why.
- **Text comes in three languages**, in `mouseflick-ui/src/words.rs` and
  `mouseflick-core/src/i18n.rs`: English, Traditional Chinese as written in
  Taiwan, Simplified Chinese. If you cannot write one of them, leave the
  English text there and say so; somebody will help.
- Comments say *why*. Every `unsafe` block says why it is sound.

Pull requests are squashed into one commit. By contributing you agree that your
work is released under the [MIT License](LICENSE).
