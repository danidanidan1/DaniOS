# The desktop

A desktop layer for Windows 11, written in Rust. It is a few ordinary programs that run on top of
your normal Windows. Stop them and you have your usual Windows again.

## Read this first

- The live desktop relies on **undocumented behaviour of the Windows shell** (a window behind the
  desktop icons, hiding the taskbar). A Windows update may break it.
- The optional clear taskbar **loads a small DLL (`danibar.dll`) into `explorer.exe`**. Security
  software may dislike that. It is off by default and everything else works without it.
- It does not inject into games or anti-cheat and does not read or change their memory or files.
  It does use a keyboard hook (for the Windows key) and sends a few synthetic key presses, and no
  promise can be made about how every anti-cheat sees that. "End task" in the dock closes the app
  you choose, games included.

Details: [SECURITY.md](../SECURITY.md#what-the-desktop-does-on-your-pc).

## Parts

| Folder | What it is |
| --- | --- |
| `desktop\` | The main program (`DaniMixer.exe`): wallpaper, dock, Start menu, panels, settings |
| `desktop\bar\` | `danibar.dll`, the optional clear taskbar |
| `tasks\` | The task manager (`DaniTasks.exe`) |
| `browser-boost\` | Optional Brave/Chrome extension: louder than 100% on YouTube and YouTube Music |
| `back-to-normal\` | Scripts that bring normal Windows back |

## Features

<!-- screenshot: docs/images/volume-panel.png -->
**Volume panel** (by the clock)
- Volume and mute for every app that plays sound, the whole PC and the microphone
- Groups for Game, Music and Chat, a game/music balance slider and three presets
- Keys that also work while another app is in front: Ctrl+Alt+Up/Down (game), Left/Right (music),
  PgUp/PgDn (chat), M (mute music), V (the panel), T (task manager). If a keyboard layout in use
  types a character with one of these (AltGr is Ctrl+Alt), that shortcut also needs the Windows key

**Live desktop**
- An animated wallpaper behind the windows, with a clock; it moves with the music
- Cards for the PC (processor, graphics, memory, drives), the music that is playing, a calendar
  with notes, and the progress of the year; snow from December to 10 January
- A dock made from your desktop: its files and shortcuts, a group for each desktop folder (up to
  six), and open windows. Extra files go into a "More" group. `first=` and `hide=` in `look.txt`
  pin names to the front or leave folders out
- Right click in the dock: open, new window, close, end task
- While it is on, the Windows taskbar and the desktop icons are hidden; the dock also comes up
  when the mouse touches the bottom edge
- Drawing pauses when windows cover the desktop, a full-screen program is running, or a video or
  3D editor is in front (`work_apps=` in `look.txt`)

<!-- screenshot: docs/images/start-menu.png -->
**Start menu** (the Windows key on its own): favourites and all installed apps, type to search,
lock, sleep, restart and shut down.

**Panel** (the clock in the dock; Windows+A and Windows+N while the Start menu is on): music
controls, volumes, shortcuts and your notifications.

**Settings window:** six colour themes, dock size, motion and smoothness, calendar notes and
holidays (Romanian and Orthodox ones in Romanian; a few widely known days in English), start-up
programs, a few Windows switches (dark mode, transparency, mouse acceleration), a searchable list
of Windows settings pages, and an optional lock screen picture in your theme's colours. The picture
you had is saved first as `lock-before.png`.

**Volume pill and pop-ups** (switched in settings): a volume indicator above the dock, and optional
notification cards at the top right.

<!-- screenshot: docs/images/task-manager.png -->
**Task manager:** what uses the PC right now, per app (processor, memory, graphics, disk,
internet); views Blocks, Cards and "This PC"; end an app, lower its priority, open its folder.

**Browser boost:** 100 to 300% volume, remembered per song, with soft limiting. Nothing leaves your
PC. Install by hand: `brave://extensions` or `chrome://extensions`, Developer mode, "Load unpacked",
pick the `browser-boost` folder.

## Install

Needs Windows 11 64-bit (Intel or AMD; the build targets `x86-64-v2`). Use the release zip, or
build first with `build.ps1`.

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1              # copy and start
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Autostart   # also start with Windows
```

No administrator rights are needed. Files go to `%LOCALAPPDATA%\DaniOS`.

On a first install the live desktop, clear taskbar, Start menu, volume pill, notification cards and
lock screen picture are **all off**. A welcome page opens so you can turn on what you want; it comes
back at each start until you press Continue. Later the switches are at the bottom of the volume
panel and in the settings window (`DaniMixer.exe --settings` while the program is running).

**Language:** English or Romanian. By default it follows Windows; choose in settings, or put
`lang=en` / `lang=ro` in `look.txt`. Install scripts and the browser extension are in English.

## Back to normal Windows

- Quickest: run `back-to-normal\Back to normal Windows.bat` (also in the install folder). It stops
  the programs, switches the desktop parts off, shows the taskbar and puts your saved lock screen
  picture back.
- Or switch "Live desktop" and "Dani Start menu" off in the volume panel, then right click the tray
  icon and choose Quit (or run `DaniMixer.exe --quit`).
- Desktop icons still hidden? Right click the desktop, View, Show desktop icons.
- Remove it: `powershell -ExecutionPolicy Bypass -File .\uninstall.ps1`. This also removes your settings
  (calendar notes are copied to Documents first); add `-KeepSettings` to keep them.

Not undone automatically: what you changed yourself in the settings window stays. A lock screen
slideshow or Windows Spotlight must be chosen again in Windows Settings (only a still picture can
be put back).

## Known limits

- Not tested on many PCs.
- Primary monitor only.
- With about 48 or more extra files, the "More" group of the dock over windows can still run off a 1080p screen.
- On battery the wallpaper draws less often, and with battery saver about once a second; it does not stop.
- Graphics card temperature and power are shown for NVIDIA only.
- `danibar.dll` stays loaded in `explorer.exe` until you sign out, so it cannot be deleted at once.
- Settings, notes and logs are small text files next to the program.
