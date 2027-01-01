# Strips on closed Mimi (port of mimi-1.2 strip.ts, strip-util.ts, strip.css, layout.ts)

The strip is the closed body at 324 x 44, radius 22. It is a second rest shape, not a panel. Text | face | time.

## What each shows
- Alarm (countdown): label (bold), clock time under it (amber); right: amber chip "9m", "<1m". For the first alarm that
  is on and in stage "soon" (10 min) or "near" (2 min, or snoozed). Changes once a minute.
- Timer: "Focus" (bold), "of 25:00" (dim); right: LED window with the time left. Changes once a second.
- Volume: speaker icon and bar left, number right. Stays 2 s after the last change. No lamp.

## When it shows, and priority
ring > open panel or card > tucked (line only) > alarm > timer > volume > closed Mimi.
It goes when its reason ends. A ring is not a strip (as in 1.2): the alarm panel opens with Stop and Snooze.
Full screen: hidden with Mimi, no wakes. Panel open: no strip; it comes back when the panel closes.
The "soon"/"near" cards come first; the strip follows them.

## Click
Alarm strip: the Alarms panel (before any Kiln reward). Timer and volume strip: Home. A drag up tucks.

## Look
Theme tokens only, 8 themes, EN/RU/AZ. A long label ends with "...". Fixed slots on the right: no layout jump.
Eyes stay normal and open (she does not sleep while a strip shows). No digits in or behind the eyes. No worn hat.

## Differences from 1.2 (on purpose)
- Volume strip: any change of the system volume that Mimi did not make (1.2: only after the wheel over Mimi).
  A change of the speaker device or mute alone shows nothing. The wheel over closed Mimi turns the volume by 4 % a
  step (music.ts) and shows the strip.
- No music strip and no update pill (not in this job). No title slide (marquee): "..." instead.
- No eye-jobs (volume squint).

## Safety
The alarm code runs before strip code. A strip fault is caught, turns strips off until restart, and never stops a ring.
