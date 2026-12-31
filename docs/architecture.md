# How the parts fit together

```
your Windows 11 ISO --> iso\build-iso.ps1 --> new ISO
                                               |  first logon: iso\first-logon.ps1
                                               v
installed Windows 11 --> optimizer\DaniOS.ps1  (settings, saved state, undo)
                     --> install.ps1           (desktop into %LOCALAPPDATA%\DaniOS)
                     --> uninstall.ps1, back-to-normal\  (the way back)
```

| Folder | Language | Job |
| --- | --- | --- |
| `optimizer\` | PowerShell 5.1 (ASCII only) | `DaniOS.ps1`, `tweaks\*.json`, `forbidden.json`, `TWEAKS.md`, `measure.ps1`, tests |
| `iso\` | PowerShell 5.1 | builds the install ISO from the user's own ISO |
| `desktop\`, `desktop\bar\`, `tasks\` | Rust | the desktop, the taskbar DLL, the task manager |
| `browser-boost\` | JavaScript | optional browser extension |
| `build.ps1` | PowerShell | builds the three Rust parts into `dist\` |

The parts are independent: the optimizer does not need the desktop and the other way round. The ISO
script copies both into `C:\ProgramData\DaniOS\setup` inside the image.

## Data

| What | Where |
| --- | --- |
| Optimizer runs (old values, log) | `%ProgramData%\DaniOS\runs\` |
| Desktop program and its settings | `%LOCALAPPDATA%\DaniOS\` |
| First logon log (ISO installs) | `%ProgramData%\DaniOS\logs\` |

## Desktop in short

`DaniMixer.exe` owns the tray icon, volume panel, hotkeys and Start menu, and starts a second
process of itself for the wallpaper. `DaniTasks.exe` is separate. `danibar.dll` is loaded into
`explorer.exe` through the XAML diagnostics interface, only if you switch the clear taskbar on.
Settings are `key=value` lines in `look.txt`, next to the program.
