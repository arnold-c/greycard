# Geotagging: the camera's own zone (2026-12-06)

The first use of [the GPX note](geotagging-from-a-gpx-track.md)'s sheet, by the tester who asked for it, was a
frame shot in the UK in November that matched at UTC+00:30 and
UTC+01:00 and not at UTC. The camera was still on summer time: an
OM-1's daylight-saving flag is set by hand and never turns itself off.
Two things made that hard to see. The sheet could not say where the
track was in time, so a zone that put every frame past its end looked
like no match at all. And the tolerance is a distance from a point,
not a window round the right zone: any zone that lands a frame inside
the recording matches, at another place along the route. This note
is what was added so the sheet reads each frame in its camera's own zone.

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

## The zone the sheet opens on (2026-12-11)

The first cut opened the sheet on "As the camera recorded it" whenever a frame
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
it the first cut's line counts the frames the zone chosen reads against their
own. Two bodies on one walk, one left on summer time, is the case this
is for: the warning is the only way to see it before the axis shows
half the ticks an hour off.

## Left for later

- Guessing the zone from frames the camera's GPS placed (its UTC
  timestamp against the capture time), for a body that writes a fix and
  no offset.

## Tests

Core: an offset read back from its text, nonsense none; the probe's
zone from either tag. Library: the zone in the row and the entry, from
a file with no row, and a library without the column learning it once.
Matching: each frame in its own zone or the fallback's, the frames that
disagree counted, the moments the plan's; the zones said listed once in
order. Window: a frame's zone on its line, the sheet opening on the
first camera's zone and each frame's own for a zone off the list, the
warning naming the zones said and counting the frames against the one
chosen, and the frames that say none counted under the cameras' own.
