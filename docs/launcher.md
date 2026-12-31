# The launcher (DaniOS.exe)

One small window over the DaniOS scripts, for people who keep their own Windows and want the
optimizations without typing commands. English and Romanian; it starts in the language of Windows.
It holds no tweak logic: it runs the scripts in `optimizer\`, `iso\` and `install.ps1`.

Keep `DaniOS.exe` in the unpacked folder, next to `optimizer\`, `iso\` and `dist\`.
It is not code signed, so Windows SmartScreen may warn you; check the SHA-256 of the zip.

| Page | What it does |
| --- | --- |
| Home | This PC, what DaniOS has applied, and "Undo everything" |
| Optimize | Profiles (Gaming Light, Safe, Gaming, Lean), a browser choice (`optimizer\browser.ps1`), a switch for every tweak, Preview, Apply |
| Desktop | Installs or removes the desktop for your account; Basic, Simple or Fancy; task manager on or off; start with Windows |
| Drivers | What Windows Update offers, and links to NVIDIA, AMD and Intel |
| Install ISO | Runs `iso\build-iso.ps1` on your own Microsoft ISO |
| Undo | Every run with its own Undo, and before/after numbers from `measure.ps1` |

"Gaming Light" is the profile the script calls `Lite`. Safe is selected at the start.

Before Apply you see the medium-risk settings (each with a switch), the apps that will be removed,
and whether Windows can make a restore point. After Apply the launcher asks `-Status` whether the
changes are in place and offers Undo right there.

Keyboard: Tab and Shift+Tab move, Enter or Space press, Esc closes, arrows and Page Up/Down scroll,
typing on the Optimize page searches. Screen reader (UI Automation) support is not there yet.

Task Manager shows about 20 MB for it; the memory it has reserved (committed) grows to about 80 MB
once the long pages were drawn. It does nothing while idle.

## Administrator rights

The window runs without them. Only Apply, Undo, installing drivers and building an ISO ask Windows
for permission, and then one Windows PowerShell is started for that one job:

- its code is on the command line, not in a file;
- it copies a fixed list of files into a new folder under `%ProgramData%` that only administrators
  can open, and runs the copy (normal users can read only the log in it);
- every file must have the SHA-256 it had when the launcher was built, and none may be behind a
  link, and `dist\` and `optimizer\tweaks\` may hold no other file; otherwise nothing runs;
- programs are looked for in the folders of Windows only, not in your own;
- only known tweak ids, profiles, run ids, editions, browser names and local `.iso` paths go onto the command line.

So if you edit a script or a tweak, build the launcher again (`build.ps1`, which builds it last so
that it knows the files in `dist\`), or run the script yourself from an administrator PowerShell.
A launcher built without `dist\` will not make an ISO with the desktop.

The log folders (`%ProgramData%\DaniOS-launch-*`, one per job) stay; you can delete them as
administrator.

Do not start it "as administrator": it then runs nothing and says so. On accounts where every
program is elevated (built-in Administrator, or UAC off) every script, also the read-only ones,
goes through the protected copy, and the launcher does not install or remove the desktop.

Before asking for permission it also refuses if this PC has an environment variable that makes .NET
load other code into PowerShell (profiler, startup hook or AppDomain manager settings), and names it.

**What this cannot stop:** a program that already runs under your account. It can set such a
variable right after the check, change or replace `DaniOS.exe` itself (which is not code signed), or
click and type in the window. UAC is not a wall against your own account; if you think something bad
runs there, clean the PC first.

## Build and test

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1     # dist\DaniOS.exe
cd launcher; cargo test                                  # read-only, no administrator
$env:DANI_TEST = 'C:\shots'; ..\dist\DaniOS.exe          # pictures of every page with made-up data
```

The icon and manifest are in `launcher\src\app.o`; after a change run `python icon.py` and
`windres app.rc app.o` in `launcher\src`.
