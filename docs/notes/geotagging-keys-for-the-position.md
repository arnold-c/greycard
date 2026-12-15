# Geotagging: keys for the position (2026-12-06)

Copy position, Paste position and Geotag from GPX... are actions in
Settings > Keys, on no key until one is given: the default keys are
crowded and these are not every day. Such an action's default chord is
a placeholder in parentheses, `(geotag)`, which no press is ever named;
the key handler compares it, and a press reaches it once the action is
bound. The keymap reads an unmoved placeholder as no key, and binding it
back to none leaves settings.json nothing to keep. Copy from a key takes
the frame on screen, not the frame a menu was last opened on.

## Tests

Window: a placeholder action on no key until bound, its key reading as
the placeholder, and back at its default with nothing kept once bound
to none; the keys sheet and Settings saying None for it.
