# DaniOS

**[Română](README.ro.md)** | English

**Reversible tweaks and an own desktop for an ordinary, licensed Windows 11.**
Security stays on. Every tweak says what it does and what it may break.

DaniOS is **not an operating system** and contains no Windows files. It is PowerShell scripts and a
few small Rust programs that you run on your own Windows.

> **Early project, first release.** It has not been tested on many PCs. Try it in a virtual
> machine first, and back up your files.

![The DaniOS desktop: moving waves, clock, cards and dock](docs/images/desktop.png)

## Three ways to use it

| | What you get | Start here |
| --- | --- | --- |
| **1. Optimizer only** | Less noise and data collection on the PC you already have. Nothing else installed. | [docs/optimizer.md](docs/optimizer.md) |
| **2. Optimizer + desktop** | The above, plus live wallpaper, dock, Start menu, volume panel and task manager | [docs/desktop.md](docs/desktop.md) |
| **3. Your own ISO** | A script turns **your** official Microsoft ISO into a DaniOS install ISO | [docs/iso.md](docs/iso.md) |

The desktop also works on its own, without the optimizer. **No typing needed:** `DaniOS.exe` in the zip is a small app
for all of it, in English and Romanian ([docs/launcher.md](docs/launcher.md)).

![The launcher: profiles, browser choice and every tweak with its own switch](docs/images/launcher-optimize-en.png)

## The promises

1. **Reversible.** The optimizer saves the old value of each setting before changing it, and undo
   puts exactly that back (also "this value did not exist"). The exceptions are listed under
   [How to undo](#how-to-undo).
2. **Security stays on.** Defender, SmartScreen, UAC, Windows Update, firewall, driver signing,
   CPU mitigations and core isolation (VBS/HVCI) are never turned off. The optimizer refuses a
   tweak that tries ([forbidden.json](optimizer/forbidden.json)).
3. **No placebo.** No "network throttling index", no timer or `bcdedit` myths, no switching off the
   page file, no mass disabling of services. No FPS numbers that nobody measured.
4. **Preview first.** `-List` and `-WhatIf` show everything before anything changes.
5. **Games and anti-cheat are left alone.** Nothing is injected into them. (The optional desktop
   does watch the Windows key; see [what it does](SECURITY.md#what-the-desktop-does-on-your-pc).)

## Compared

| | Plain Windows 11 | [Atlas](https://atlasos.net/) | DaniOS |
| --- | --- | --- | --- |
| What it is | Windows as Microsoft ships it | A package applied to Windows 11 by Atlas Manager | Scripts and an optional desktop |
| Where it is meant to go | - | A [fresh installation](https://atlasos.net/docs/install/requirements/) | An installed PC, or your own ISO |
| Editions | All | Not Home, LTSC or Server | Windows 11 x64; not yet tested per edition |
| Removing it | - | [Reinstall Windows](https://atlasos.net/docs/faq/reverting/); single choices can be changed in its folder | `-Undo`, with the exceptions below |
| Defender, updates, CPU protections | Microsoft defaults | Defender kept by default; you [choose](https://github.com/Atlas-OS/Atlas) these settings during setup | Never turned off, there is no option to |
| How much it changes | Nothing | More than DaniOS | Less, on purpose |
| Own desktop | No | Changes interface defaults | Optional, its own |
| Maturity | - | Established, with documentation and a community | New |
| Licence | Commercial | GPL-3.0 | MIT |

Checked against Atlas's own site and repository on 31 December 2026; things change, so read theirs.
Atlas is a good project. If you want a deeper change and reinstalling is fine for you, look at it.
DaniOS is for people who want to stay close to normal Windows and be able to go back.

### Measured numbers

Nothing is claimed until it is measured, with [optimizer/measure.ps1](optimizer/measure.ps1).

| Clean Windows 11 (build 26200) in a virtual machine, 6 GB RAM, 8 processors | Before | After Lean | After Gaming Light |
| --- | --- | --- | --- |
| Memory in use, 4 minutes after start | 2.26 GB | 2.06 GB | **1.95 GB** |
| Running processes | 120 | 114 | **83** |
| Time to start | 59 s | 47 s | **35 s** |
| Processor use while idle | 5 % | 6 % | 5 % |

Each number is the mean of two restarts, without internet and without our desktop. Two restarts differ by up to
0.1 GB. The processor use did not get better, and Windows uses more memory on a PC that has more of it.

On a virtual PC with **4 GB RAM** and 4 processors, installed from a DaniOS ISO, Gaming Light **with** our desktop
(Simple) used **2.01 GB** (mean of two restarts, with Windows Update working in the background).

Do not expect more FPS from tweaks alone.

### Three looks, changed whenever you like

| Look | What you get | Our memory use* |
| --- | --- | --- |
| **Basic** | Normal Windows with our wallpaper and a clear taskbar | 2 MB |
| **Simple** | Our dock, Start menu and cards on a still picture, no animations | 23 MB |
| **Fancy** | The same with the moving background and effects | 39 MB |

*Private memory of all our programs together, measured in the virtual machine above. A PC with 4 GB of memory or
less, or no graphics driver, starts with Simple. In front of a full-screen game nothing is drawn.

## Quick start

Download the zip from this repository's **Releases** page, check it against the `.sha256` file
next to it (`Get-FileHash`) and unpack it. Then start `DaniOS.exe`, or use PowerShell in that folder:

```powershell
# look first: changes nothing
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -List
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Apply -Profile Safe -WhatIf

# apply (PowerShell "as administrator")
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Apply -Profile Safe

# the desktop, if you want it (normal PowerShell, no administrator)
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Look simple      # or basic, fancy
```

All tweaks: [optimizer/TWEAKS.md](optimizer/TWEAKS.md). Profiles: **Safe** (ads, suggestions, data collection), **Gaming** (Safe plus a few game
settings), **Lean** (also removes some apps and features), **Gaming Light** (`-Profile Lite`: for weak PCs, everything above plus less in the background). Details: [docs/optimizer.md](docs/optimizer.md).

The programs are **not code signed**, so Windows SmartScreen may warn you. Do not switch
SmartScreen off; check the SHA-256, or build from source (below).

## How to undo

```powershell
# optimizer (as administrator): the last run, or all of them
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Undo last
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Undo all

# desktop
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
```

In a hurry: run `back-to-normal\Back to normal Windows.bat`.

**What undo cannot fully bring back:**
- **Removed apps** (Lean and Gaming Light profiles). Undo tries to register them again; if that fails, you install
  them from the Microsoft Store. Data kept only inside such an app can be lost.
- **Apps left out of your own ISO.** They were never installed; get them from the Store.
- **Temporary files** that Storage Sense deletes after you turn it on.
- Things **you** changed in the desktop's settings window (dark mode, start-up programs).

## Known limits

- Not tested on many PCs yet. The desktop shows on the **primary monitor only**.
- The desktop relies on undocumented behaviour of the Windows shell; a Windows update may break it.
- The programs speak English and Romanian; the optimizer speaks English only.
- More: [docs/desktop.md](docs/desktop.md#known-limits), [docs/faq.md](docs/faq.md).

## Build from source

You need [Rust](https://rustup.rs); Visual Studio is not needed.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
powershell -ExecutionPolicy Bypass -File .\build.ps1     # results in dist\
```

## Help out

Small, real tasks for beginners: [docs/good-first-issues.md](docs/good-first-issues.md).
How to add a tweak or build and test: [CONTRIBUTING.md](CONTRIBUTING.md). Report a security
problem privately: [SECURITY.md](SECURITY.md). Changes: [CHANGELOG.md](CHANGELOG.md).
How the parts fit together: [docs/architecture.md](docs/architecture.md).

## Licence

MIT, see [LICENSE](LICENSE). Built with help from AI.

DaniOS is **not affiliated with, endorsed by or supported by Microsoft**, or by the Atlas project.
Windows is a trademark of Microsoft. You need your own Windows licence; DaniOS does not activate
or bypass anything.
