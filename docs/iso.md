# Your own DaniOS ISO

`iso\build-iso.ps1` takes **your own official Windows 11 ISO** and makes a new ISO that installs
Windows 11 with DaniOS added. DaniOS never downloads, ships, activates or bypasses Windows. Do not
share the finished ISO: it contains Windows.

**Early work: try it in a virtual machine first.** Installing Windows can erase a disk, so back up
your files.

The full, current instructions (options, USB stick, what differs from a normal install, what to do
if the script is stopped) live next to the script: **[iso/README.md](../iso/README.md)**.

In short:

```powershell
# PowerShell as administrator, in the DaniOS folder
powershell -ExecutionPolicy Bypass -File .\iso\build-iso.ps1 -Iso D:\Win11.iso -Out D:\DaniOS.iso -Profile Safe -WhatIf
powershell -ExecutionPolicy Bypass -File .\iso\build-iso.ps1 -Iso D:\Win11.iso -Out D:\DaniOS.iso -Edition Pro -Profile Safe
```

Setup still asks for language, keyboard, product key, licence terms and which disk. At the first
logon the chosen profile is applied and, if `dist\` was there when you built the ISO, the desktop
is installed. Apps left out of the image cannot be brought back with undo; get them from the Store.
