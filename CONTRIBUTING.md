# Contributing

Thank you. Small changes are welcome, and you do not need to be an expert. Ready tasks are in
[docs/good-first-issues.md](docs/good-first-issues.md). Please follow the
[code of conduct](CODE_OF_CONDUCT.md).

## The rules that do not bend

- Everything must be reversible.
- Security stays on. Nothing that weakens Defender, SmartScreen, UAC, Windows Update, firewall,
  driver signing, CPU mitigations or VBS/HVCI. Nothing that touches anti-cheat or games.
- No placebo tweaks and no unmeasured speed claims.
- No Microsoft files, no activation or licence bypass.
- Nothing private in files, logs or screenshots (names, e-mail, folders under your user name).

## How to send a change

1. Press **Fork** on GitHub, then clone your fork.
2. Make a branch: `git checkout -b my-change`.
3. Change one thing.
4. Run the tests (below), commit, push, open a pull request.

Fixing a typo? You can edit the file directly on the GitHub website.

## Add a tweak

A tweak is **one JSON object** in one of the files in `optimizer\tweaks\` (each file is a list).

```json
{
  "id": "game-mode",
  "title": "Game Mode on",
  "why": "Windows gives the game priority over background work. It is on by default; this only matters if it was switched off.",
  "risk": "none",
  "breaks": "Rarely a game stutters with Game Mode; switch it off then.",
  "profiles": ["Gaming"],
  "minBuild": 22000,
  "restart": false,
  "actions": [
    {
      "type": "registry",
      "path": "HKCU\\Software\\Microsoft\\GameBar",
      "name": "AutoGameModeEnabled",
      "kind": "DWord",
      "value": 1
    }
  ]
}
```

| Field | Rule |
| --- | --- |
| `id` | unique, lower case letters, digits and `-` |
| `title`, `why`, `breaks` | plain words, never empty. If nothing breaks, say "Nothing." |
| `risk` | `none`, `low` or `medium` |
| `profiles` | any of `Safe`, `Gaming`, `Lean`; `[]` means only with `-Include` |
| `minBuild` | lowest Windows build (22000 is the first Windows 11) |
| `restart` | `true` or `false` |
| `actions` | one or more of `registry`, `service`, `task`, `appx`, `power`, `feature` |

**Evidence is required.** In the pull request say where the setting is documented (preferably
Microsoft's own documentation, with a link), what you saw before and after, and on which Windows
build. "A video said so" is not evidence.

**Undo is required.** The script saves the old value for you, but you must try it: apply your tweak,
undo it and check that the old state is back. Use a virtual machine, not your main PC. An `appx`
action can only be undone partly, so it needs a clear `breaks` text.

The script refuses anything on [optimizer/forbidden.json](optimizer/forbidden.json). Do not remove
entries from it to make a tweak pass.

Then regenerate the list with `.\optimizer\make-docs.ps1` (it rewrites `optimizer\TWEAKS.md`).

Check your change without changing Windows:

```powershell
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -List
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Apply -Profile Lean -Include your-id -WhatIf
```

## Add or improve a language

- **Easiest: translate a page.** Copy `README.md` to `README.xx.md` (`xx` is the language code),
  translate it, and add a link at the top of the other READMEs.
- **Fix Romanian or English wording** in the programs: search the text in `desktop\src` or
  `tasks\src`. Both languages sit side by side: `tr("English", "Română")`.
- **A third language in the programs** is not a drop-in file today: `tr` takes exactly two texts.
  It needs a small design change first. Open an issue before you start.
- The optimizer's texts (tweak `title`, `why`, `breaks`) are English only for now.

## Build and test

You need Windows 11 and [Rust](https://rustup.rs). Visual Studio is not needed.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

Tests:

```powershell
powershell -ExecutionPolicy Bypass -File .\optimizer\tests\run-tests.ps1
powershell -ExecutionPolicy Bypass -File .\iso\tests\run-tests.ps1
cd desktop;       cargo test --locked; cd ..
cd desktop\bar;   cargo test --locked; cd ..\..
cd tasks;         cargo test --locked; cd ..
```

The desktop test `hard::this_pc` reads real hardware (a `C:` drive and the Windows graphics load
counter). It can fail on a PC or CI machine without a graphics card. Skip it with
`cargo test -- --skip this_pc`.

If `cargo` picks up another `gcc` from your PATH and linking fails, use `build.ps1`, which selects
the right linker.

PowerShell files in `optimizer\` and `iso\` must stay Windows PowerShell 5.1 and ASCII only.
CI runs the same checks on every pull request.
