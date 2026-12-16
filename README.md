# Mimi

A small "dynamic island" with eyes for Windows 11. Mimi hangs from the top of the screen and shows:

- the song that plays (any player in the Windows media controls), with a seek bar and synced lyrics from LRCLIB
- a Spotify panel (optional, needs your own Spotify app Client ID and Premium for playback control)
- alarms and timers, set with mouse-wheel drums or by typing ("in 25 min Tea"), plus an optional Google Calendar iCal feed
- a file converter: drop a file on Mimi and pick what it becomes
- network and headphone battery status

Built with Tauri 2, TypeScript (Vite, Bun) and Rust.

## Run

```
bun install
bun run tauri dev
```

The file converter also needs Python 3, the `converting-files` script at `%USERPROFILE%\.dsh\skills\converting-files\scripts\convert.py` (not in this repo yet), and the tools it calls: Pandoc, LibreOffice, ImageMagick and FFmpeg.

## Privacy

Mimi stores its settings only on your PC, in `%APPDATA%\com.mimi.island\` (Spotify login, alarms, calendar address). Nothing is sent anywhere except:

- LRCLIB gets the song title and artist, to find lyrics
- Spotify gets requests only when you connect your account
- your calendar host gets a request only for the iCal address you paste

## Security

Please report a security problem privately through GitHub's "Report a vulnerability" (Security tab), not in a public issue.
