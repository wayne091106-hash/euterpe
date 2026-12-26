# Euterpe

A music player for the YouTube Music catalogue. Rust core, Tauri 2 shell, Svelte 5 interface.

## What it does

- Search, library, playlists, radio, charts, import from YouTube Music, CSV and other services.
- Recommendations made on this device from what was played, finished, skipped and liked. Every suggestion says why, and a song or singer can be ruled out.
- Seven player themes that follow the song. In *Field* every song you have played is a star: point at one to see when, press it to hear it again.
- Now and then a song you may like between those of your own lists, as often as you choose or never.
- One library on all your devices through your own Google Drive, and going on with a song where another device stopped.
- Queues that end at a chosen minute, run from slow to fast, follow the covers' colours, play only the choruses, or lead from one song to another.
- A page of likely favourites with the reasons, drawn from how each song is listened to and sharpened by choosing between two songs.
- Import that skips songs it already knows, adds several pasted links at once and offers a song link that was just copied.
- A Google Takeout archive can be dropped in as it is. Playlists and plays are taken with their dates; comments, searches and subscriptions are never read. Songs an earlier import got wrong are listed for removal. Lists that hold names only are matched by title, singer, version and language, and a search the service puts off is waited for.
- Synchronised lyrics with an editor, desktop lyrics, a recogniser, sleep timer, equaliser, own start and end marks, speed without a change of pitch.
- Requests from guests' phones, mixtapes, title chains and a guessing game.
- Traditional and Simplified Chinese, English and Japanese.

## Layout

| Path | What it holds |
|---|---|
| `core/` | Catalogue client, library database, sound engine, lyrics, recogniser, recommendations. No interface code. |
| `app/` | The Tauri shell: windows, tray, media keys, queue and player, sign-in, desktop lyrics, guest requests. |
| `ui/` | The interface. `pages/` are screens, `parts/` are shared pieces, `worlds/` are the drawn player themes, `lib/` holds state, words and helpers. |
| `docs/release.md` | How to publish and how automatic updates work. |
| `docs/design/agreed.md` | The design rules every screen follows. |

## Build

Needs Rust 1.96, Node 24, Bun and, on Windows, the WebView2 runtime.

    cd ui && bun install --frozen-lockfile && node_modules/.bin/vite build
    cd ../app && ../ui/node_modules/.bin/tauri build

On Windows, build in a folder with a short path, or set `CARGO_TARGET_DIR` to one: the linker stops at 260 characters.

For work on the interface, run `npx vite --port 4792` in `ui/` and start the app with
`TAURI_CONFIG='{"build":{"devUrl":"http://127.0.0.1:4792"}}' cargo run`. The official player refuses many songs
when the page comes from an IP address, so test it with the packaged interface.

## Test

    cargo test -p euterpe-core --lib
    cargo run -p euterpe-core --example titles <file>    # how upload titles are read
    cargo run -p euterpe-core --bin cli -- eval <library.db>  # recommendation measurements
    cargo run -p euterpe-core --bin cli -- ahead <library.db> # guesses later saves from earlier ones

`EUTERPE_DATA` points the app at another data folder.

Syncing can be tried without Google. Build with `--features fake`, start `cargo run -p euterpe-core --features fake --example
fake_drive`, and run two copies with `EUTERPE_CLOUD=http://127.0.0.1:9777` and different data folders. Such a copy
does not open the browser: it names the page as `ask.test` in the answer of `cloud`, and opening that signs it in. For the code on
a phone, `http://127.0.0.1:9777/agree` stands for the person's consent. For the real service see `docs/release.md`.

## Playback

Two ways, chosen per song:

- **Direct:** the sound is decoded here. Equaliser, speed, crossfade, waveforms and gapless playback need this.
- **Official player:** YouTube's own embedded player, visible whenever it plays. With `official` on it is shown whole and nothing
  lies over it. Otherwise the song's cover stands in front for about four seconds after a start or a jump, and narrow places
  crop the sides of the picture.

If the service declines direct sound, the app uses the official player for the next twelve hours. It does not try to get
around that. Direct playback is not covered by YouTube's terms of service. A build for an app store should set
`official` to true and keep it there.

## Privacy

Listening history, ratings and lyrics stay in the local database, together with a short log of errors. With syncing on,
liked songs, playlists, plays, three taste settings and the current queue are also kept in a hidden folder of the
person's own Google Drive, which only this program can open. There is no server of ours in between. Permission
for it is given in the person's own browser on a computer, and in the system's account window on a phone, which then keeps it; without
Google's services a phone shows a code instead. Signing in to YouTube Music happens on Google's own page. Its session cookies are kept in the app's web view and in the system's credential store, and signing
out removes both. The recogniser compares sound with the user's own songs on this device first, then turns a few seconds
into a fingerprint and sends that to Shazam; the recording itself is never sent. A recording that was not recognised is
kept on this device so it can be tried again later, and can be deleted on the recogniser page. Humming is compared on this
device only. Guest requests are served on the home network only, under a random address that ends
with the session. Lyrics come from LRCLIB; the song name and artist are sent there.

## Platforms

| Platform | State |
|---|---|
| Windows 10 and 11 | Built and tested. |
| Android | Built and run on an emulator with Android 16: import, search, both ways of playing, lyrics, the drawn player themes and the back button. The music goes on in the background, with controls on the lock screen, in the notification and on headsets; tested for minutes in deep sleep, after long pauses and with the page's process taken away. Songs that need the official player are skipped while the app is out of sight. Not yet run on a phone. |
| macOS, Linux | The code is shared and passes the compiler. Never linked or run, see `docs/release.md`. |
| iOS | Passes the compiler. Needs a Mac and an Apple signing account. |

## Resource use

Private working set of all processes of the Windows release, 1280x820 at 150 %, 358 liked songs, version 0.4.1:

| State | Memory | Processor |
|---|---|---|
| Window closed, in the tray | 36 to 49 MB | 0 % |
| Home, paused | 370 to 380 MB | 1 to 2 % of one core |
| Home, official player playing | 660 to 680 MB | 25 to 33 % of one core |
| Library, official player playing | 595 to 605 MB | 19 to 30 % of one core |
| Large player with the official player | 500 to 590 MB | 38 to 56 % of one core, by theme |
| Minimised, official player playing | 140 to 190 MB | 30 to 40 % of one core |

The rows for the tray, the large player and the minimised window were measured with 0.4.0 on another day; the browser part varies
by up to 100 MB between days.

The program itself takes 18 to 38 MB, and levels off near 80 MB after two hundred quick song changes. A sweep every minute
hands idle memory back to the system. The interface stops drawing while the window is minimised. The rest is WebView2 and,
while it plays, YouTube's embedded player. Limits on graphics memory given to the browser made no difference.

## Not affiliated

Euterpe is an independent project. It is not affiliated with or endorsed by Google, YouTube, Shazam or LRCLIB, whose names
belong to their owners. It hosts no music. Each person is responsible for following the terms of the services they use with it.

## Third-party work

The fingerprint in `core/src/recognize.rs` follows [ShazamAPI](https://github.com/Numenorean/ShazamAPI), which credits
[SongRec](https://github.com/marin-m/SongRec) (GPL-3.0) as its source. The typefaces in `ui/` are under the SIL Open Font
License 1.1, and the decoder `symphonia` is under the MPL 2.0.


Simplified and traditional lyrics are converted with `ferrous-opencc` (Apache-2.0), which carries the OpenCC
dictionaries (Apache-2.0). The other packages are named in `Cargo.lock` and
`ui/bun.lock`; each carries its own licence.

## Licence

GNU General Public License, version 3. See [LICENSE](LICENSE).
