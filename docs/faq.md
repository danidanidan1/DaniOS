# Questions

**Is this a modified Windows?** No. It contains no Windows files. It changes settings on your own
Windows and adds a few programs.

**Do I need a licence?** Yes, your own. DaniOS does not activate or bypass anything.

**Will I get more FPS?** Do not expect it. Nothing is claimed until it is measured.

**Does it turn off Defender or updates?** No, and there is no option to.

**Is it safe with anti-cheat games?** The optimizer does not touch games or anti-cheat services.
The desktop does not inject into games, but it uses a keyboard hook and a few synthetic key
presses; no promise can be made for every anti-cheat. If in doubt, use the optimizer only, or quit
the desktop before playing.

**Windows says the program is unknown.** The programs are not code signed. Check the SHA-256 of the
download, or build from source. Do not turn SmartScreen off.

**Settings shows "some settings are managed by your organization".** Some privacy tweaks use policy
values, which cause this message. `-Undo` removes them.

**A Windows update changed something back, or broke the desktop.** Run `-Status` to see what is
still in place. If the desktop misbehaves, run `back-to-normal\Back to normal Windows.bat`.

**The desktop icons are gone.** Right click the desktop, View, Show desktop icons.

**Does it send data anywhere?** The DaniOS programs have no code that connects to the internet.
Building from source downloads Rust
libraries.

**How is it different from Atlas?** See the table in the [README](../README.md#compared).
