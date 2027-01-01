# Strips on closed Mimi (port of mimi-1.2 strip.ts, strip-util.ts, strip.css, layout.ts)

Closed Mimi without a strip is 70 x 32, radius 16. The strip is the closed body at 324 x 44, radius 22. It is a second
rest shape, not a panel. Text | face | time.
The music strip is the exception: 236 x 32, radius 16, face | cover | title | bars (board C).

## What each shows
- Alarm (countdown): label (bold), clock time under it (amber); right: amber chip "9m", "<1m". For the first alarm that
  is on and in stage "soon" (10 min) or "near" (2 min, or snoozed). Changes once a minute.
- Timer: "Focus" (bold), "of 25:00" (dim); right: LED window with the time left. Changes once a second.
- Volume: speaker icon and bar left, number right. Stays 2 s after the last change. No lamp.
- Music: face 52 wide at the left, the cover (two joined notes on a square without one), the title (bold, one line, "..."),
  five level bars (the tint's colour on Night and White, else the accent). No lamp. Only while a song with a title plays; it goes on pause or stop. The cover is decoded once per song,
  off the UI thread. The data is the music panel's copy of the Windows media session.

## Level bars
The bars move at 20 fps from the speaker's one peak value (pet/bars.rs): fixed weights, a short history, a fast rise and a
slow fall; silence settles them low. Only their rectangle is drawn again. No audio is captured. The clock and the meter run
only while the music strip is visible and playing: they stop on pause, with a panel open, tucked, in full screen, during a
ring and with reduced motion (the bars then stand still). A test run makes up a level with MIMI_TEST_LEVEL=1
(debug and testhooks builds, core/src/audio.rs).

## When it shows, and priority
ring > open panel or card > tucked (line only) > alarm > timer > volume > music > closed Mimi.
It goes when its reason ends. A ring is not a strip (as in 1.2): the alarm panel opens with Stop and Snooze.
Full screen: hidden with Mimi, no wakes. Panel open: no strip; it comes back when the panel closes.
The "soon"/"near" cards come first; the strip follows them.

## Click and hover
A click on a strip opens what a click on closed Mimi opens: the Alarms panel for the alarm strip; else Kiln if a reward
waits; else Music while a song plays; else the last section of this run, or Tasks. Hover works on a strip too, and opens
Music or the section (PANELS.md). A drag up tucks.

## Look
Theme tokens only, 8 themes, EN/RU/AZ. On Night (the default) and White, the body takes a tint from the song's cover
(while it plays, or is paused), else from the wallpaper, else from the theme. The six colour themes keep their own. No tint
during a ring. A long label ends with "...". Fixed slots on the right: no layout jump.
Eyes stay normal and open (she does not sleep while a strip shows). No digits in or behind the eyes. No worn hat.

## Differences from 1.2 (on purpose)
- Volume strip: any change of the system volume that Mimi did not make (1.2: only after the wheel over Mimi).
  A change of the speaker device or mute alone shows nothing. No volume strip for a change while the Volume panel is open. The wheel over closed Mimi turns the volume by 4 % a
  step (music.ts) and shows the strip.
- Music strip: no hover or click of its own. No update pill (not in this job).
  No title slide (marquee): "..." instead.
- No eye-jobs (volume squint).

## Safety
The alarm code runs before strip code. A strip fault is caught, turns strips off, and never stops a ring. Strips are tried again after 60 s, up to 3 times in a run.
