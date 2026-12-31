# Good first issues

Each block is ready to paste as a GitHub issue (title = heading). Add the label `good first issue`.

## 1. Add screenshots
Add the PNG files listed in `docs/images/README.md`, taken in a clean virtual machine, and put them
into the README and docs where the `<!-- screenshot: ... -->` comments are.
**Done when:** the pictures show on GitHub and contain nothing private.

## 2. Hardware test fails without a graphics card
`this_pc` in `desktop/src/hard.rs` needs drive C and the graphics load counter. Split it into small
tests and mark the hardware ones `#[ignore]` with a reason.
**Done when:** `cargo test` passes on a virtual machine; then remove the skip in `.github/workflows/ci.yml`.

## 3. "More" group is taller than the screen
With several dozen desktop files, the "More" group in `desktop/src/dock.rs` goes off screen. Use
more columns or add scrolling.
**Done when:** 80 files can all be reached.

## 4. Wallpaper should stop on battery (optional setting)
Today it only draws less often. Add a setting "pause on battery".
**Done when:** the switch is in the settings window in both languages.

## 5. Temperature for AMD and Intel graphics
Only NVIDIA shows temperature and power. Research which official Windows way can give it for
others; a written answer with links is already useful.
**Done when:** it works, or the issue explains why not.

## 6. Make a third language possible
`tr(en, ro)` allows two languages. Propose (issue comment first) a simple design where a new
language is one file, then move one screen to it.
**Done when:** the settings window works with the new design in EN and RO.

## 7. Translate the README
Make `README.xx.md` for your language and link it from the other READMEs.
**Done when:** a native speaker finds it natural.

## 8. Test on your PC and report
Run `-List` and `-Apply -Profile Safe -WhatIf`, and if you have a virtual machine, apply and undo.
Report your Windows edition, build and language, and anything wrong.
**Done when:** the results are in the issue.

## 9. Measure the README numbers
In a clean Windows 11 virtual machine, run `optimizer/measure.ps1` before and after each profile,
the same minutes after a restart, three times each.
**Done when:** the README table has real numbers and the method is written down.

## 10. Check the evidence of one tweak
Pick a tweak in `optimizer/tweaks/`, find Microsoft's documentation for its setting and check it on
the current Windows build. If it does nothing, say so.
**Done when:** the result, with links, is in the issue.

## 11. Desktop on the second monitor
The live desktop uses the primary monitor only. Start with the wallpaper on all monitors.
**Done when:** two monitors of different sizes both show it. (Bigger task; ask first.)
