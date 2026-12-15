# Geotagging: the camera's zone, and the track seen (2026-12-06)

The first use of [the GPX note](geotagging-from-a-gpx-track.md)'s sheet, by the tester who asked for it, was a
frame shot in the UK in November that matched at UTC+00:30 and
UTC+01:00 and not at UTC. The camera was still on summer time: an
OM-1's daylight-saving flag is set by hand and never turns itself off.
Two things made that hard to see. The sheet could not say where the
track was in time, so a zone that put every frame past its end looked
like no match at all. And the tolerance is a distance from a point,
not a window round the right zone: any zone that lands a frame inside
the recording matches, at another place along the route. This section
is what was added so the sheet answers that itself.

## The camera's own zone

EXIF 2.31 (2016) gives each date an offset, `OffsetTimeOriginal` for
the capture, `+HH:MM`. It is the word of the clock that wrote the date,
not of the place: a body left on summer time says `+01:00`, and
13:45:46 `+01:00` is 12:45:46 UTC whatever the country. So it is the
zone a geotag wants. The probe reads it (`Probe::zone`, minutes east of
UTC), else TIFF/EP's `TimeZoneOffset` in whole hours; a Nikon's World
Time stands in as `OffsetTimeOriginal` already. The index keeps it in
`capture_zone`, added in the same unreleased step as the GPS columns
([the GPX note](geotagging-from-a-gpx-track.md)), so a library from before reads every head again once.

The zone list gains "As the camera recorded it", first: each frame in
its own zone, one that says none at this computer's, as before. The
sheet opens on it when any frame says a zone. Under a zone chosen by
hand, a red line counts the frames whose cameras said another, with the
zone most of them said; under the cameras' own, a line counts the
frames read at this computer's. Each frame's line shows its time with
its zone, `2026-11-21 13:45:46 +01:00`.

A per-frame list of every zone that would match was considered and
left out: every zone that lands a frame inside the recording matches,
each at a real place, so the list shows the ambiguity without settling
it. What settles it is information the timestamps do not carry: the
camera's offset, a photo of a clock, or seeing the frames against the
track in time.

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

## A clock in a frame

A row under Clock correction: the frame of a clock (a phone, the GPS
logger's screen) and the time it shows. Set puts the correction that
takes the frame's camera time to that time in the field. A time of day
is taken on the frame's day or the one either side, whichever is
nearest; a whole date and time as it is. The time is read in the zone
the sheet falls back on, the one chosen or, under "As the camera
recorded it", this computer's, as darktable reads it (a GPS shows local
time and stores UTC); the frame's in the zone the sheet reads it in,
its camera's own under "As the camera recorded it". The first cut read
the clock in the camera's zone and then took the camera's zone off
again: a camera on +01:00 reading 14:00 beside a phone on UTC reading
13:00 came out an hour off, when it was right. The gap between the two
zones is now added back (`correction_from_clock`'s `ahead`), so only
the clock being off is corrected. It is the one input that fixes a
drifting clock exactly, for a camera that writes no zone.

## Keys

Copy position, Paste position and Geotag from GPX... are actions in
Settings > Keys, on no key until one is given: the default keys are
crowded and these are not every day. Such an action's default chord is
a placeholder in parentheses, `(geotag)`, which no press is ever named;
the key handler compares it, and a press reaches it once the action is
bound. The keymap reads an unmoved placeholder as no key, and binding it
back to none leaves settings.json nothing to keep. Copy from a key takes
the frame on screen, not the frame a menu was last opened on.

## Left for later

- A map under the drawing.
- Guessing the zone from frames the camera's GPS placed (its UTC
  timestamp against the capture time), for a body that writes a fix and
  no offset.

## Tests

Core: an offset read back from its text, nonsense none; the probe's
zone from either tag. Library: the zone in the row and the entry, from
a file with no row, and a library without the column learning it once.
Matching: each frame in its own zone or the fallback's, the frames that
disagree counted, the moments the plan's; the axis's span, bars, ticks
and its reach; the drawing fitted north up at one scale, by the cosine,
segments apart and over the date line, a single place a dot, thinning
within its tolerance; a clock's correction on the nearest day. Window:
the track line's span, a frame's zone on its line, the sheet opening
on the cameras' zone and warning against another, the axis and the
marks in the preview, a clock photo's Set; a placeholder action on no
key until bound and back. The GPX fuzz target draws every track it
reads.
