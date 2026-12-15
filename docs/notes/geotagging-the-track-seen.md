# Geotagging: the track seen (2026-12-06)

The first use of [the GPX note](geotagging-from-a-gpx-track.md)'s sheet, by the tester who asked for it, matched a
frame at more than one zone ([the camera's-zone note](geotagging-the-cameras-own-zone.md)). The sheet could not
say where the track was in time, so a zone that put every frame past
its end looked like no match at all; and the tolerance is a distance
from a point, not a window round the right zone, so any zone that lands
a frame inside the recording matches, at another place along the route.
Seeing the frames against the track, in time and in space, settles
which.

## The track in time

The track line ends with the span of the track in UTC. Above the
frames' lines, a time axis: each segment of the track a bar, a break a
gap, each timed frame a tick, blue where it is placed, grey where it
keeps its position, red off the track. A zone or a correction moves the
ticks together, so a clock an hour out is every tick an hour past the
track. The axis spans the track and the frames, a twentieth more each
side, never more than four lengths of the track (at least four hours)
past an end; a frame further off sits at the end, shorter. Lightroom's
tracklog offset dialog shows the two ranges side by side the same way.

## The track drawn

Below the axis, the shape of the track with no map under it: projected
flat about its middle latitude, longitude by the cosine so the shape is
not stretched, north up, fitted to the box at one scale, each segment a
line of its own and the longitudes run on across the date line. Each
frame found on it is a dot; the pointer over a frame's line draws its
dot larger. A segment is thinned (Ramer–Douglas–Peucker) to what moves
the line by more than half a pixel, so a day at a point a second costs
a few hundred points on screen. The drawing is the box's pixels as SVG
path commands, Slint's `Path` with the box as its view box, so the dots
are placed in the same pixels.

## The part of the track drawn (2026-12-11)

A logger left running all day draws a track tens of kilometres long,
and the hour of frames on it is a few pixels. Under the drawing:

- The time axis moves from above the drawing to below it, and right
  under the axis a bar spans the same time, its thumb the part drawn.
  The thumb dragged pans; an end of it dragged, or the wheel over the
  bar, zooms, down to a hundredth of the span; a press off the thumb
  moves it there; a double-click shows the whole. Tab reaches it, and a
  press on it gives it the keys, as the panel's sliders take them: the
  arrows pan a tenth of the part (with Shift a whole part), plus and
  minus zoom about its middle, Home and End go to either end, and any
  other key, Escape among them, is the sheet's. Axis and bar on one
  scale need one pair of times, the axis's ends under the bar; the
  part's own times are said between them while it is less than the
  whole. The first version had the bar on a span of its own, the
  axis's times above, the bar's beside the switch, and the part shaded
  on the axis: three readings of one thing, which the tester found out
  of place.
- **Only while the frames were taken** narrows that one span, axis and
  bar together, to the frames found on the track, padded by the
  tolerance or a twentieth of their span, whichever is more, and held
  to the track (`geotag::reach`); off, it is the axis's whole
  (`geotag::axis_span`, the first cut's). With no frame found it takes every
  timed frame's span, so a clock hours out draws nothing and says so
  rather than falling back to the whole day. A frame past the span sits
  at its end, as one past the first cut's axis did. [The frames'-part note](geotagging-the-frames-part-first-the-whole-a-click-away.md) replaces the switch:
  the drawing opens on the frames, and a button shows the whole.

The part is cut from the track by time (`Track::between`), and the
drawing fits what is left, so zooming in time zooms the drawing in
space: the fit is to the part's points, not a crop of the whole. A
frame is marked when its moment is in the part, give or take the
tolerance, so a frame matched to a point just outside is still shown.
The matching never sees the part; it is a way of looking, nothing
more, and a Geotag places every frame the plan places whatever is
drawn.

A map under the drawing (the first cut's left-for-later) would make the zoom a
map's zoom; this is the cheap half of it.

## The pointer over a frame's line (2026-12-11)

The first cut drew the frame's dot larger. Among frames shot a few seconds apart
the larger dot was under its neighbours' and the same blue. The dot is
now drawn again over all the others, larger and in yellow, and the
frame's tick on the time axis is drawn the same, so the line shows
where the frame was placed in time and in space. A tick names its
frame (`Tick::frame`) for this.

The other way round, the pointer over a dot lights its line, and a
click on the dot picks the line: it stays lit, and the list scrolls it
to its middle, until a second click lets it go. On a dense track the
question is as often "which frame is this dot" as "where is this
frame". A dot's place to click is wider than the dot, and of two that
overlap the later frame's is on top.

## Left for later

- A map under the drawing.

## Tests

Track: a part is its points in that time, segments cut and empty ones
left out. Matching: the axis's span, bars, ticks and its reach, and
over a span given, segments outside it left out; a part of a span by
its shares; the drawing fitted north up at one scale, by the cosine,
segments apart and over the date line, a single place a dot, thinning
within its tolerance. Window: the axis and the marks in the preview,
each tick naming its line; a part marking only its frames and saying
its times; a click on a dot picking its line; the bar taking the keys
once pressed. The GPX fuzz target draws every track it reads.
