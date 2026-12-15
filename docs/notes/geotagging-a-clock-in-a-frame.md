# Geotagging: a clock in a frame (2026-12-06)

A camera whose clock drifted needs a correction to the second, and the
surest source of it is a frame of a clock taken during the shoot: a
phone, or the GPS logger's own screen.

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

## The clock photo, off until asked for (2026-12-11)

The tester read "From a photo of a clock" as the frame whose zone the
sheet takes, and its time field as a mystery. It is neither: it works
out the clock correction from a frame of a clock and the time it shows
(the first cut), and the clock shows the camera's zone's time too, so it can
say nothing of the zone. The row is now **Correct from a photo of a
clock** behind a switch, off each time the sheet opens, its controls
greyed until it is on; on, a line says what to do with it. A list of
frames to take the zone from was the tester's guess at it; the zone
list names every zone the cameras said already ([the camera's-zone note](geotagging-the-cameras-own-zone.md)), so it would
add a second way to one choice.

## Tests

Matching: a clock's correction on the nearest day, a whole date as it
is, nonsense none; a clock in another zone than the camera's not
counted off. Window: a clock photo's Set, nonsense and a frame with no
time leaving the field; the camera's zone counted once under "As the
camera recorded it".
