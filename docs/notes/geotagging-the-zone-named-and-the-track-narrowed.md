# Geotagging: the zone named, and the track narrowed (2026-12-11)

Asks from the tester of [the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md), after using its sheet on a day's walk,
and a second round after trying the first.

## The zone the sheet opens on

[The camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md) opened the sheet on "As the camera recorded it" whenever a frame
said a zone. It reads each frame right, but the list does not say what
the zone is, and the tester read it as the sheet not having used the
offset it warned about. The sheet now opens on the fixed zone the
first frame that says one says (`OffsetTimeOriginal`), `UTC+01:00`
named in the list. A zone the list does not offer opens on "As the
camera recorded it" as before; no frame saying one, on this
computer's.

Where the cameras said more than one zone, the first is still the one
opened on, and a red line says so, names every zone said, and points to
"As the camera recorded it", which reads each frame in its own; under
it [the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)'s line counts the frames the zone chosen reads against their
own. Two bodies on one walk, one left on summer time, is the case this
is for: the warning is the only way to see it before the axis shows
half the ticks an hour off.

## The part of the track drawn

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
  (`geotag::axis_span`, [the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)'s). With no frame found it takes every
  timed frame's span, so a clock hours out draws nothing and says so
  rather than falling back to the whole day. A frame past the span sits
  at its end, as one past [the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)'s axis did. [The frames'-part note](geotagging-the-frames-part-first-the-whole-a-click-away.md) replaces the switch:
  the drawing opens on the frames, and a button shows the whole.

The part is cut from the track by time (`Track::between`), and the
drawing fits what is left, so zooming in time zooms the drawing in
space: the fit is to the part's points, not a crop of the whole. A
frame is marked when its moment is in the part, give or take the
tolerance, so a frame matched to a point just outside is still shown.
The matching never sees the part; it is a way of looking, nothing
more, and a Geotag places every frame the plan places whatever is
drawn.

A map under the drawing ([the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)'s left-for-later) would make the zoom a
map's zoom; this is the cheap half of it.

## A frame left as it is

The line of a frame the geotag leaves as it is, off the track or with
no capture time, sits on a pale orange band, its words in the body's
color, so the ones to look into are seen down a long list without
reading each line.

## The clock photo, off until asked for

The tester read "From a photo of a clock" as the frame whose zone the
sheet takes, and its time field as a mystery. It is neither: it works
out the clock correction from a frame of a clock and the time it shows
([the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)), and the clock shows the camera's zone's time too, so it can
say nothing of the zone. The row is now **Correct from a photo of a
clock** behind a switch, off each time the sheet opens, its controls
greyed until it is on; on, a line says what to do with it. A list of
frames to take the zone from was the tester's guess at it; the zone
list names every zone the cameras said already (above), so it would
add a second way to one choice.

## A larger sheet

The sheet is wider, 868 pixels, its drawing 820 by 220, and its type a
step larger than the panels' (14 px for the settings and messages, 13
for the lines and the axis, 18 for the title): it is read through, not
glanced at. Its height is what it asks or the window less a margin,
whichever is less, the frames' list giving up its room first, down to
three lines.

## The pointer over a frame's line

[The camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md) drew the frame's dot larger. Among frames shot a few seconds apart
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

## Copy and paste said

Copy position said what it took on the status line; Paste position
said nothing outside Cull, where a culling key's word goes up over the
picture. Paste now says on the status line where the position came
from and on how many frames it went, before the paste lands, so a
frame the paste takes out of the filtered list is said after it.

The tester asked for the copy's word larger. The status line is one
plate every message in the window shares, at one size, and one message
larger than the rest would say it mattered more than they do. In Cull,
where a paste and a culling key already put their word up over the
picture, a copy now does too, "Position copied" or "No position to
copy"; elsewhere the status line says it as before.

## A frame left out by hand

With Replace on over frames that mostly have positions, the tester
wanted to keep some of them as they were, and the switch is all or
nothing; with it off, a frame on the track that should not be placed
(a photo of the car park the logger was left in) had no way out short
of leaving the sheet and choosing again. Each line Geotag writes now
sits on a blue band, and a click on it leaves its frame out: the band
goes, the line says so, the count and the button drop by one, and its
dot and tick turn grey, as a frame keeping its position does, since
both stay as they are. A click on it again puts it back. A screen
reader hears each line as a check, on while the frame is written.

Leaving out is a fifth outcome of the plan (`Outcome::LeftOut`), laid
over it by `geotag::leave_out` from the set of frames the sheet keeps,
so the counts, the axis, the drawing and Geotag itself follow from the
plan as they did. The set outlives every change of the fields: a zone
tried, a correction typed or Replace turned on leaves out what was
left out. A line Geotag would not write anyway, kept or off the
track, takes no click.

## How far a position moves

A line that replaces a position said only that it did, and the tester
could not tell a camera's GPS fixed a few metres better from a frame
placed on the wrong side of town. It now says how far the track's
place is from the one the frame has, along the ground (great circle
on the Earth's mean radius, `geotag::distance`): whole metres under a
kilometre, kilometres to a tenth past it. One moving further than
50 m has a red `!` before its name and its words in red, and the
summary counts those over every frame, past the lines shown. A frame
keeping its own position says how far the track's is too, as a reason
to turn Replace on or not, unmarked since nothing moves.

Fifty metres is past a street's width and past what a phone's or a
camera's GPS wanders in the open, so a move that far is to another
place, not the same one fixed better; under it, a replacement is the
noise of two receivers. The sheet keeps each frame's position as shown
(set here, an XMP's, or its camera's) rather than whether it has one,
to measure from.

## What a geotag says when it is done

The status line said "Geotagged 212 frames" and nothing of the
frames that had a position already, which the sheet counted and then
closed over. It now adds, in the words signed off on the issue,
"Replaced the position on 12 frames" or "Kept the image's position on
12 frames", whichever happened, so a run that touched positions says
so after the sheet has gone.

## Tests

Track: a part is its points in that time, segments cut and empty ones
left out. Matching: the zones said listed once in order; the axis over
a span given, segments outside it left out; the reach the axis's whole,
the frames found padded and held to the track, every timed frame's
where none is found, the axis's whole where none is timed; a part of a
span by its shares. Window: the sheet opening on the first camera's
zone and each frame's own for a zone off the list; the warning naming
the zones said and counting the frames against the one chosen; the
axis's ends with the switch off and on, a part marking only its frames
and saying its times, frames all off the track drawing nothing; each
tick naming its line; the lines of frames left as they are marked
off; the axis there with the track before a correction reads.
