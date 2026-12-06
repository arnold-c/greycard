# Geotagging: the frames' part first, the whole a click away (2026-12-14)

[The narrowed-track note](geotagging-the-zone-named-and-the-track-narrowed.md)'s **Only while the frames were taken** narrowed the time axis and
the bar under it to the frames found on the track. The tester, using
it on a day's walk, wanted it the other way about: open on the frames,
since that is the part that matters, but without the switch fencing
the bar in. Narrowed, the bar could not be dragged or zoomed past the
frames' time, so a look at the track either side meant turning the
switch off and finding the place again.

## One span, opened on the frames

The axis and the bar always span the axis's whole (`geotag::axis_span`,
[the camera-zone note](geotagging-the-cameras-zone-and-the-track-seen.md)'s): the track and the frames, a twentieth more. The part drawn
opens on the frames found on the track (`geotag::framed`, what [the narrowed-track note](geotagging-the-zone-named-and-the-track-narrowed.md)'s
`geotag::reach` computed with the switch on, padded by the tolerance or
a twentieth of their span and held to the track), as shares of that
span (`geotag::shares`, `geotag::part` the other way). It is the bar's
thumb like any other part, so it can be dragged, widened or narrowed
past the frames as far as the track goes.

## One button for the two views

The switch is a button under the bar. While the part drawn is the
frames' or narrower it reads **Show the whole track** and shows the
whole; while it is wider, whatever widened it, it reads **Zoom to the
frames** and goes back. Wider is the test, not "not the frames' part":
a part panned off the frames at their width, or zoomed into one of
them, is a closer look, and the way out of it is the whole. The sheet
decides from the frames' part the window gives it, so the label
follows the bar as it is dragged with no round trip.

With no frame found on the track (a clock hours out, a track of the
wrong day) there is nothing to zoom to: the drawing opens on the whole,
and the button reads **Zoom to the frames**, greyed. Zoomed in by
hand, it reads **Show the whole track** again. [The narrowed-track note](geotagging-the-zone-named-and-the-track-narrowed.md) drew the frames'
own span off the track in that case, an empty box saying so; the whole
track, the ticks past its end, says the same and shows the track.

A frames' part narrower than the bar's least (a hundredth of the span)
is widened about its middle to it, so the button never sets a part the
bar would jump out of at the first step; one that is the whole span is
no part, and the button is greyed as with none.

## Following the frames

The frames' part moves as the fields move the frames: a zone tried, a
correction typed, the tolerance changed. A part drawn that is still
the frames' part, or the whole with none found, follows it; one the
hand has moved stays where it was put. So the sheet opened before a
clock correction lands on the frames once the correction is typed, and
a part chosen by hand is not taken away by a change of zone. A new
track starts over, on its own frames.

## Tests

Matching: the frames' span padded and held to the track, none with
none found; a part's shares, the other way from `part`. Window: the
drawing opening on the frames' part, the button showing the whole and
zooming back from anything wider, a narrower part drawing only its
frames and staying put as the tolerance changes; with no frame found,
the whole, the button greyed until zoomed by hand, and the frames'
part taken once a correction finds them; the frames' part held to the
bar's least and none where it is the whole.
