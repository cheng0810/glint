# Glint input method and drag patch

Upstream: winit 0.30.13, obtained from the published crate.
Modified by the Glint project on 2026-12-30.
Original sources and license notices are retained.

Only the X11 code for Linux is changed, in `src/platform_impl/linux/x11`; every
change is marked with `Glint:`. Windows uses this copy as well, unchanged.

Upstream destroys the input context whenever a text field loses the focus, and
creates another for the next one. The input method then starts over in its first
language, so a key that returns to the last one, like Shift in Fcitx, does
nothing. The new context also has no focus before the first key, so the menu of
the input method does nothing either.

- A context made for input is kept, and only reset and unfocused.
- A context gets the focus with the text field, if the window has it.
- A context takes no focus and no text while there is no text field.

The names of dragged files may arrive only after the files have left the window.
Upstream still reports them, so Glint would go on offering to open them, and the
next files dropped would open the earlier ones. Such late names are ignored.

Remove the copy when upstream does all of this.
