# RelAI native theme

This is the `crates/fluxr-win32` crate from
[FluxR-lang](https://github.com/Ryd-rb/FluxR-lang/tree/6fe5f1ce7cf77f672208b7e45e3e970eae3db0a7/crates/fluxr-win32),
revision `6fe5f1ce7cf77f672208b7e45e3e970eae3db0a7`, under its MIT license
(included as `LICENSE`). The manifest and source files are retained from that
revision. The upstream crate's lockfile is omitted; RelAI's root lockfile governs
the dependency resolution.

RelAI uses this local Windows-only dependency because the pinned upstream frame
ABI selects `system` or `dark` but has no palette customization hook. The core
FluxR language dependency remains pinned upstream. This crate is excluded from
the root workspace so upstream native window tests are not implicitly run by
RelAI's workspace checks.

The palette customization is centralized in `src/windows/dark.rs`: graphite
surfaces, a blue-violet primary action, pale periwinkle focus and selection
accents, and cool neutral text. System high contrast still uses standard Windows
controls and colors.

RelAI opts in to two additive frame fields. Both default to false.

- With `touch_targets`, buttons, inputs, checkboxes and selection rows have a minimum
  44-DIP target, text has a minimum 16-DIP size, and explicit button widths expand
  to fit their label. At client heights up to 720 DIP, the dark workspace uses a
  192-DIP navigation rail and tighter outer spacing. Native scrolling and the
  pinned composer remain available when content exceeds the client size.
- The `gamepad` field enables XInput navigation while the root window is foreground.
  D-pad up/down moves between enabled controls. Left/right changes a select/list
  choice or the caret in a multiple-selection list. A activates the focused
  button/checkbox or toggles the multiple-selection item. B focuses the message
  composer, and LB/RB scrolls history by three quarters of a viewport.
  Text entry uses the usual Windows keyboard.

In the designated message composer, Enter inserts a new line and Shift+Enter
activates Send. Ctrl+Enter also activates the default button.

Controller sampling uses a 33-ms native timer, stops on application deactivation,
and checks disconnected controller slots at most every two seconds. Connection
and reactivation establish a button baseline, so a held button cannot activate
an action on return. No global input is synthesized, and no controller settings
are changed. On ROG Xbox Ally X (2025, RC73XA), use a controller mode that exposes XInput; desktop
mouse emulation remains managed by Armoury Crate/Windows.

These additions are in `src/lib.rs`, `src/windows.rs` and
`src/windows/gamepad.rs`, with the Windows XboxController API feature in the
manifest. Native layout/state and button-edge contracts cover them without
images or visible UI automation. Physical-device visual and controller review
is still required before claiming hardware validation.

When updating FluxR, replace this crate with the same new upstream revision as
the core dependency, retain its license, and preserve or replace these opt-in
contracts along with the palette. If upstream adds equivalent supported APIs,
prefer them and remove the corresponding local customization.
