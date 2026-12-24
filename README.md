# Mimi

A small "dynamic island" with eyes for Windows 11. Mimi hangs from the top of the screen and shows:

- the song that plays (any player in the Windows media controls), with a seek bar and synced lyrics from LRCLIB
- a Spotify panel (optional: Spotify Premium and a free Spotify developer app; Mimi walks you through it)
- alarms and timers, set with mouse-wheel drums or by typing ("in 25 min Tea"), plus an optional Google Calendar iCal feed
- a file converter: drop a file on Mimi and pick what it becomes
- network and headphone battery status

Built with Tauri 2, TypeScript (Vite, Bun) and Rust.

## Download

Get `Mimi_x.y.z_x64-setup.exe` from [Releases](https://github.com/saltycookie0001-glitch/mimi/releases/latest) and run it. Mimi starts with Windows by default; turn this off in the tray menu ("Start with Windows").

**Old version? Install 1.0 by hand.** Mimi 0.3.1 and older cannot update to 1.0 by themselves. Download [Mimi_1.0.3_x64-setup.exe](https://github.com/saltycookie0001-glitch/mimi/releases/download/v1.0.3/Mimi_1.0.3_x64-setup.exe) (direct link) and run it over your old Mimi. Your alarms and settings stay. After that, updates work by themselves.

The installer is not code-signed, so Windows SmartScreen may say "Windows protected your PC". Click **More info**, then **Run anyway**. Each release lists the file's SHA-256, so you can check the download with `Get-FileHash`.

**Updates:** Mimi checks GitHub for a new version a minute after it starts and every 6 hours. When there is one, an "Update to x.y.z" button shows on the main menu (or use "Check for updates" in the tray). Each update is signed; Mimi refuses a file without a valid signature. Version 0.1.0 has no updater: install 0.2.0 or newer by hand once.

**Greeting voice:** Mimi says hello when Windows starts ("Good morning!", "Good afternoon!", "Good evening!"), and introduces herself the very first time. Turn it off in the tray menu ("Greeting voice"). The voice was made with [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M) (Apache-2.0).

**File converter:** needs no Python. Most picture conversions (png, jpg, gif, bmp, tiff, ico, avif, pdf) run inside Mimi and need no extra tool. For other files, the first time you convert a type, Mimi offers to install the free tools it needs (Pandoc, LibreOffice, ImageMagick or FFmpeg) with winget. LibreOffice is large (about 350 MB) and Windows may ask for permission.

**Spotify:** you can see and control what plays in the Spotify app with no setup (Music card). The full Spotify panel needs Spotify Premium and your own free Spotify developer app, because Spotify allows only 5 users per app. Click Spotify on the main menu: Mimi shows the 3 steps.

## Run from source

```
bun install
bun run tauri dev
```

The file converter (`src-tauri/src/convert.rs` and `src-tauri/src/convert/`) is a Rust port of [converting-files](https://github.com/oaustegard/claude-skills/tree/main/converting-files) by Oskar Austegard (MIT, see `src-tauri/converter/LICENSE`). It calls these tools (Mimi installs them on first use, or run):

```
winget install JohnMacFarlane.Pandoc TheDocumentFoundation.LibreOffice ImageMagick.ImageMagick Gyan.FFmpeg
```

## Privacy

Mimi stores its settings only on your PC, in `%APPDATA%\com.mimi.island\` (Spotify login, alarms, calendar address). Nothing is sent anywhere except:

- LRCLIB gets the song title and artist, to find lyrics
- Spotify gets requests only when you connect your account
- your calendar host gets a request only for the iCal address you paste

## Security

Please report a security problem privately through GitHub's "Report a vulnerability" (Security tab), not in a public issue.
