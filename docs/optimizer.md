# The optimizer

`optimizer\DaniOS.ps1` changes a list of Windows settings, and can put them back. It runs on
Windows PowerShell 5.1 (already in Windows) and needs no modules.

<!-- screenshot: docs/images/optimizer-whatif.png -->

## Commands

```powershell
cd <the DaniOS folder>\optimizer
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -List                          # all tweaks
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -List -Profile Lean            # one profile
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -Apply -Profile Safe -WhatIf   # preview
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -Apply -Profile Safe           # apply (admin)
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -Status                        # past runs
powershell -ExecutionPolicy Bypass -File .\DaniOS.ps1 -Undo last                     # or: all, or a run id
```

| Option | Meaning |
| --- | --- |
| `-Include id,..` | Also apply these tweaks |
| `-Exclude id,..` | Leave these out |
| `-Json` | With `-List`: machine-readable output |
| `-Yes` | Do not ask for confirmation |

Exit codes: `0` ok, `1` some tweaks failed, `2` bad arguments, `3` not administrator.

## Profiles

[optimizer/TWEAKS.md](../optimizer/TWEAKS.md) lists every tweak: why it exists, its risk, what may
break and what it changes. `-List` shows the same on your PC.

| Profile | What for |
| --- | --- |
| `Safe` | Ads, suggestions and data collection |
| `Gaming` | Safe plus a few game settings (Game Mode, no background recording, and so on) |
| `Lean` | Also removes some apps and optional features, and turns off more extras |

Some tweaks are in no profile; pick them with `-Include`. **Read the "may break" line** shown before
you confirm.

## Measure it yourself

```powershell
powershell -ExecutionPolicy Bypass -File .\measure.ps1 -Out before.json     # after a restart, a few minutes later
powershell -ExecutionPolicy Bypass -File .\measure.ps1 -Out after.json      # same way, after applying
powershell -ExecutionPolicy Bypass -File .\measure.ps1 -Compare before.json after.json
```

It only reads. It does not measure FPS.

## How undo works

Before each change the old value is written to
`%ProgramData%\DaniOS\runs\<date-time>\state.json`, with a `log.txt` next to it. The folder is
writable by administrators only, so a normal program cannot plant a false "old value". The script
also tries to make a System Restore point; undo does not depend on it.

Removed apps are the exception: undo tries to register them again, and if that fails it prints the
Store link. If someone else changed a setting after DaniOS did, undo says so and still restores the
old value. If you applied several runs, `-Undo all` is the safe way back.

If you elevate with a different administrator account than the one on the desktop, user settings go
to the desktop user and app removal is skipped.

## What it will never do

[forbidden.json](../optimizer/forbidden.json) lists what no tweak may touch: Defender, SmartScreen,
UAC, Windows Update, firewall, security services, VBS/HVCI, CPU mitigation settings, page file,
anti-cheat and Xbox services, Store and runtime apps, and more. The script stops if a tweak file
asks for one of these.

## Adding a tweak

See [CONTRIBUTING.md](../CONTRIBUTING.md#add-a-tweak).
