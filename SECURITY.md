# Security

MouseFlick runs with administrator rights, so that gestures also work in
programs that have them. Security problems are taken seriously.

**Please report them privately**, through
[a security advisory](https://github.com/Ray7Hwang/mouseflick/security/advisories/new),
and not in a public issue. You can expect an answer within a week. Only the
latest release is supported.

Good to know when looking for problems:

- MouseFlick connects to the network only when you press *Check for updates*:
  one request to GitHub's release page, with nothing about you in it. Updates are never
  downloaded or installed by themselves.
- Programs opened by an action, and links opened from the settings window,
  start with MouseFlick's own (administrator) rights.
- The config says what gets run. Whoever can write `config.toml` can have
  programs started with those rights: keep `MouseFlick.exe` in a folder that
  only you or administrators can write to, such as one in `C:\Program Files`.
- The config lies beside the program. If several people use a computer, each
  should have a copy of their own.
- Mouse input made by other programs is ignored, so that they cannot trigger
  gestures. (The `accept-injected` feature, for automated tests, turns that
  off. Releases are built without it.)
- The optional stroke log stays on your computer. It is off by default.
