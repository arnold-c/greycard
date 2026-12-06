# Geotagging: the wheel over the drawing (2026-12-14)

[The narrowed-track note](geotagging-the-zone-named-and-the-track-narrowed.md)'s bar under the time axis zooms with the wheel, about the time
under the pointer. The drawing above it, where the eye is, took no
wheel: a tester reached for it there first, as over a map.

## About the place pointed at

The wheel over the drawing zooms the part drawn as over the bar, by
the same steps (a fifth in, a quarter out), through the bar's own
`zoom`, so the bar's least, its clamps, and its snap to the whole hold
the same. The drawing is space and the bar is time, so the place
pointed at is turned into a time: the time of the track's point drawn
nearest it (`geotag::drawing::nearest`, the drawing's projection
fitted the same way and searched over the part's points, not the
thinned line), as a share of the axis. Zooming in about it keeps that
moment in the part drawn; the drawing fits itself to the part again,
so the place moves on screen, but toward the middle, not out of the
box. A track that crosses itself is found at whichever pass is drawn
nearest, the same as a dot would be.

Where the part has no points drawn ("No track points in this part")
there is nothing to point at, and the wheel zooms about the part's
middle, as plus and minus on the bar do.

The dots keep the pointer: the drawing's wheel sits under them, and a
wheel over a dot passes through to it.

## Tests

Matching: the time of the point drawn nearest a place, none for no
track. Window: the wheel over the west end of a walk zooms in about
its start, over the east end about its end, and back out to the whole.
