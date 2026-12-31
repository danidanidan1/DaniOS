# Security

## Report a security problem

**Do not open a public issue.** Go to the **Security** tab of this repository and press
**Report a vulnerability** (GitHub private security advisory). Say which version, what happens and
how to repeat it. Do not include private data.

This is a small project run in spare time: there is no bounty and no promised response time.
Only the newest release gets fixes.

## What the desktop does on your PC

**`danibar.dll` (only if you switch on the clear taskbar)**
- Is loaded into `explorer.exe` through the Windows XAML diagnostics interface.
- Finds the two background rectangles of the taskbar and sets how see-through they are.
- Creates a hidden message window so that it can be switched on and off, and stops watching the
  taskbar a few seconds after it found them.
- Reads and writes no files and has no network code.
- Stays loaded until you sign out, even when switched off.

**Keyboard hook (only while the desktop's Start menu or volume pill is on)**
- A standard low-level keyboard hook inside `DaniMixer.exe`. Like every such hook it receives each
  key press.
- It acts on: the Windows key on its own, Windows+A and Windows+N, the volume keys, and it notes
  Windows+S / Windows+Q so that search is left to Windows. Other keys are only used to know that
  the Windows key was not pressed alone.
- It does **not** store, log or send what you type.
- It sends a few synthetic key presses (an unused key and the Windows key release) so that Windows
  does not open its own Start menu.

**Also**
- The Ctrl+Alt shortcuts are ordinary registered Windows hotkeys.
- The panel and pop-ups read your notifications through the official Windows API, only after
  Windows allows it. They stay on your PC; "clear" removes them from Windows.
- The task manager and the dock can end processes you choose.
- No DaniOS program has code that connects to the internet.
- The desktop runs as a normal user, without administrator rights.

## The optimizer and the ISO script

Both need administrator rights to change things. Read a script before you run it. Saved old values
are kept in a folder only administrators can write. The ISO script uses only the ISO you give it;
the checks it makes cannot prove that ISO is original.

Release files are **not code signed**. Compare the SHA-256.
