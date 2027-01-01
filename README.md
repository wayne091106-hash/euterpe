<div align="center">

<img src="docs/pictures/icon.png" width="96" alt="">

# Euterpe

**A music player where the song is a night sky.**

Plays the YouTube Music catalogue and the files on your computer or phone. Rust, Tauri and Svelte. Windows and Android, with previews for macOS and Linux.

English · [繁體中文](README.zh-TW.md)

</div>

<img src="docs/pictures/field.webp" width="100%" alt="The Field theme: star trails turning over an open-air screen while the song plays">

<p align="center"><sub>One song from start to end, sped up. The bright star is the seek bar: take hold of it and drag. The others are songs you have played, so your sky fills up as you listen. Click a star to hear that song again.</sub></p>

## Seven places to listen

Each theme shows how far the song has come in its own way, and by default the player picks one to suit the song. Most come in a light and a dark version.

<table>
<tr><td width="50%"><img src="docs/pictures/sail.webp" alt="Tide: the water rises as the song goes on"></td><td width="50%"><img src="docs/pictures/eclipse.webp" alt="Eclipse: crescents of light through the leaves"></td></tr>
<tr><td align="center"><sub>Tide: the water rises as the song goes on</sub></td><td align="center"><sub>Eclipse: crescents of light through the leaves</sub></td></tr>
<tr><td><img src="docs/pictures/rain.webp" alt="Shower: the rain passes by the end"></td><td><img src="docs/pictures/dome.webp" alt="Dome: sunlight wanders across the wall"></td></tr>
<tr><td align="center"><sub>Shower: the rain passes by the end</sub></td><td align="center"><sub>Dome: sunlight wanders across the wall</sub></td></tr>
<tr><td><img src="docs/pictures/roof.webp" alt="Skylight: seen from above, shadows turn with the hour"></td><td><img src="docs/pictures/plain.webp" alt="Plain: when you only want the cover"></td></tr>
<tr><td align="center"><sub>Skylight: seen from above, shadows turn with the hour</sub></td><td align="center"><sub>Plain: when you only want the cover</sub></td></tr>
</table>

## It learns from how you listen

What you finish, skip, replay and save all count, and it is worked out on your own computer. Every suggestion says why it is there, and you can rule out a song or a singer for good. Playing your own lists, it can slip in a song you have not saved yet, as often as you like or never.

The home page is a row of stations, each started with one press: familiar and new songs mixed, songs like the one playing, your favourites, songs you have not heard for a while. You choose how much of the mix is new and what the suggestions listen to.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/pictures/home-light.webp">
  <img src="docs/pictures/home-dark.webp" width="100%" alt="The home page: what plays now, and stations that start with one press">
</picture>

## Your music, drawn

Every song keeps the colours of its cover, so a playlist looks like itself and a month of listening has a shape.

<img src="docs/pictures/recap.webp" width="100%" alt="The recap page: a month of listening as stacked colours">

<table>
<tr><td width="50%"><img src="docs/pictures/library.webp" alt="Library"></td><td width="50%"><img src="docs/pictures/playlists.webp" alt="Playlists"></td></tr>
<tr><td align="center"><sub>Library</sub></td><td align="center"><sub>Playlists</sub></td></tr>
</table>

## And also

- **Saved is not the same as favourite.** Songs come into the library through a heart; a star marks the ones you love. Play either, or let favourites come up more often.
- **Your own files too.** Add folders, drop files on the window or open them from another app: MP3, FLAC, WAV, AAC, ALAC, OGG, Opus and AIFF. A file of a song you have saved plays in its place, with no connection needed. Files without a cover get one drawn for them. On Android you pick from the folders that hold music.
- **Bring everything along.** Drop in a Google Takeout archive as it is, or a CSV, or paste links. Comments, searches and subscriptions in the archive are never read.
- **What is this song?** Recognises what is playing around you or on the computer. A recording it could not place is kept for another try. Humming searches your own songs.
- **Lyrics in time**, with an editor and a version that floats on the desktop. Traditional and Simplified Chinese are converted for you.
- **Queues with a plan.** End at 23:00 sharp, build from slow to fast, follow the colours of the covers, or play only the choruses.
- **Friends can ask for songs** from their phones on the same Wi-Fi, no app needed.
- **One library on every device** through a hidden folder in your own Google Drive. There is no server of ours.
- **Keeps itself up to date.** A computer fetches new versions and puts them in place when nothing plays. A phone tells you and installs them from inside the app.
- **Quiet when hidden.** In the tray it takes 36 to 49 MB and no processor time.
- English, 繁體中文, 简体中文, 日本語.

## Get it

**[Download the latest version](https://github.com/wayne091106-hash/euterpe/releases/latest)**

| | |
|---|---|
| Windows 10 and 11 | `x64-setup.exe`. Used daily. The installer has no paid certificate, so Windows may ask once: *More info*, then *Run anyway*. |
| Android 8 and later | `arm64.apk`. Used on a phone, though not on many models yet. |
| macOS on Apple silicon | `aarch64.dmg`. Preview: builds and starts on a test machine, nobody has used it yet. |
| Linux | `.AppImage` or `.deb`. Preview, the same as macOS. |

The downloads start with YouTube's own embedded player. The equaliser, speed, crossfade and, on Android, music with the screen off need direct playback, which is a switch in the settings. Syncing is in the Windows and Android downloads.

A version you build yourself starts with direct playback. You need Rust 1.96, Node 24 and Bun, plus WebView2 on Windows.


    cd ui && bun install --frozen-lockfile && node_modules/.bin/vite build
    cd ../app && ../ui/node_modules/.bin/tauri build

More on building, testing, playback and memory use: [docs/development.md](docs/development.md). Releases and sync keys: [docs/release.md](docs/release.md).

## Good to know

**Privacy.** Listening history, ratings and lyrics stay in the local database, together with a short log of errors. With syncing on,
liked songs, playlists, plays, three taste settings and the current queue are also kept in a hidden folder of the
person's own Google Drive, which only this program can open. There is no server of ours in between. Permission
for it is given in the person's own browser on a computer, and in the system's account window on a phone, which then keeps it; without
Google's services a phone shows a code instead. Signing in to YouTube Music happens on Google's own page. Its session cookies are kept in the app's web view and in the system's credential store, and signing
out removes both. The recogniser compares sound with the user's own songs on this device first, then turns a few seconds
into a fingerprint and sends that to Shazam; the recording itself is never sent. A recording that was not recognised is
kept on this device so it can be tried again later, and can be deleted on the recogniser page. Humming is compared on this
device only. Your own sound files are only read, and what they are called stays on this device; only looking up lyrics or similar songs sends a title and an artist. Guest requests are served on the home network only, under a random address that ends
with the session. Lyrics come from LRCLIB; the song name and artist are sent there. To look for a new version the app reads one file from this project's releases on GitHub; the setting for updates turns that off.

**Not affiliated.** Euterpe is an independent project. It is not affiliated with or endorsed by Google, YouTube, Shazam or LRCLIB, whose names
belong to their owners. It hosts no music. Each person is responsible for following the terms of the services they use with it. Direct playback is not covered by YouTube's terms of service; the player can also be set to use YouTube's own embedded player only.

**Third-party work.** The fingerprint in `core/src/recognize.rs` follows [ShazamAPI](https://github.com/Numenorean/ShazamAPI), which credits
[SongRec](https://github.com/marin-m/SongRec) (GPL-3.0) as its source. The typefaces in `ui/` are under the SIL Open Font
License 1.1, and the decoders `symphonia` and `opuscule` are under the MPL 2.0.

Simplified and traditional lyrics are converted with `ferrous-opencc` (Apache-2.0), which carries the OpenCC
dictionaries (Apache-2.0). The other packages are named in `Cargo.lock` and
`ui/bun.lock`; each carries its own licence.

**How it was made.** Designed and directed by one person, with the code written together with an AI assistant, Claude.

**Pictures.** They show a demo library: classical titles, drawn covers and invented listening history.

**Licence.** GNU General Public License, version 3. See [LICENSE](LICENSE).
