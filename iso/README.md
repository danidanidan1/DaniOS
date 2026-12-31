# Make your own DaniOS install ISO

`build-iso.ps1` takes **your own official Windows 11 ISO** and makes a new ISO that installs
Windows 11 with DaniOS added. DaniOS never downloads, ships or activates Windows. You need your
own licence. Do not share the finished ISO: it contains Windows.

**Early work: try it in a virtual machine first.**

## Back up first
Installing Windows can erase a disk. **Copy your files to another drive before you start**, and
know where your licence is (Settings, System, Activation).

## What you need
- The Windows 11 ISO from <https://www.microsoft.com/software-download/windows11>
- A PC with Windows 11, PowerShell opened **as administrator**, about 35 GB free on an NTFS drive
- This repository. For the desktop to be on the ISO, run `build.ps1` first (it makes `dist\`)
- Optional: the Windows ADK ("Deployment Tools"). If `oscdimg` is there it is used, otherwise the
  ISO is written with a component that is already part of Windows

## Build
```powershell
cd <the DaniOS folder>
# 1. look first: changes nothing
powershell -ExecutionPolicy Bypass -File .\iso\build-iso.ps1 -Iso D:\Win11.iso -Out D:\DaniOS.iso -Profile Safe -WhatIf
# 2. list the editions in your ISO
powershell -ExecutionPolicy Bypass -File .\iso\build-iso.ps1 -Iso D:\Win11.iso -Out D:\DaniOS.iso
# 3. build, with the edition your licence is for
powershell -ExecutionPolicy Bypass -File .\iso\build-iso.ps1 -Iso D:\Win11.iso -Out D:\DaniOS.iso -Edition Pro -Profile Safe
```
| Option | Meaning |
| --- | --- |
| `-Profile Safe\|Gaming\|Lean` | Which tweaks run at the first logon (default `Safe`) |
| `-Edition` | Name (`Pro`, `Windows 11 Home`) or number from the list |
| `-WorkDir` | Where the temporary files go (NTFS; default: the folder of `-Out`) |
| `-LocalAccount` | Ask setup to hide the Microsoft account screen (see below) |
| `-WhatIf` | Show what would happen, do nothing |

The script prints the SHA-256 of your ISO and refuses images that are not Windows 11 (x64) or that
already carry an answer file. These checks cannot prove an ISO is original: get it from Microsoft.

## Make the USB stick
Use [Rufus](https://rufus.ie) (8 GB stick or larger, which will be erased):
pick the DaniOS ISO and press Start. If Rufus asks about "Customize Windows installation",
**leave every box unchecked**, otherwise it may replace the DaniOS answer file.
[Ventoy](https://www.ventoy.net) also works: copy the ISO onto a Ventoy stick.

## Install
Boot from the stick (and press a key when asked). Setup asks what it always asks: language,
keyboard, product key, licence terms, and **which disk**. DaniOS never picks or wipes a disk.
Then create your account. At the first logon a window shows the progress: tweaks first, then the
desktop. You can use the PC meanwhile. Log: `C:\ProgramData\DaniOS\logs\first-logon.log`.

## What is different from a normal install
- The image holds only the edition you chose
- With `-Profile Lean`, some preinstalled apps are left out of the image (`-WhatIf` lists them; `Safe`
  and `Gaming` remove none). **Undo cannot bring these back**;
  get them again from the Microsoft Store. Store, App Installer, WebView2, codecs, Windows
  Security and the Xbox parts games need are never removed
- The privacy questions of setup are answered with "off" (`ProtectYourPC=3`, "Express settings"
  off). Check Windows Security, App and browser control, afterwards: SmartScreen should be on
- The manufacturer registration page is skipped
- The chosen tweak profile runs once; the desktop is installed with "start with Windows"
- Scripts and tools are in `C:\ProgramData\DaniOS\setup` (only administrators can change them)

Not changed: Defender, Windows Update, UAC, firewall, activation, and the hardware requirements
(TPM, Secure Boot, CPU).

### Undo
```powershell
powershell -ExecutionPolicy Bypass -File C:\ProgramData\DaniOS\setup\optimizer\DaniOS.ps1 -Undo all
powershell -ExecutionPolicy Bypass -File C:\ProgramData\DaniOS\setup\uninstall.ps1   # the desktop
```

### Local account
By default Windows decides how you create your account. `-LocalAccount` adds the documented
setting `HideOnlineAccountScreens`. Microsoft changes this behaviour between versions, so it may
have no effect on some builds. No account or password is stored on the ISO.

## If the script was stopped
It unmounts and cleans up by itself, also after an error or Ctrl+C. If the PC lost power or the
window was closed, open PowerShell as administrator:
```powershell
Get-WindowsImage -Mounted                       # shows stuck mounts
Dismount-WindowsImage -Path <that path> -Discard
Clear-WindowsCorruptMountPoint
Dismount-DiskImage -ImagePath <your ISO>        # if the ISO is still mounted
```
Then delete the `danios-iso-...` folder.

## Tests
`powershell -ExecutionPolicy Bypass -File .\iso\tests\run-tests.ps1` (no administrator, no DISM).
