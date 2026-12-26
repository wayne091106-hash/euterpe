# Development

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

    cargo test -p euterpe-core
    cargo run -p euterpe-core --example titles <file>    # how upload titles are read
    cargo run -p euterpe-core --bin cli -- eval <library.db>  # recommendation measurements
    cargo run -p euterpe-core --bin cli -- ahead <library.db> # guesses later saves from earlier ones

`EUTERPE_DATA` points the app at another data folder. `EUTERPE_SILENT=1` plays without sending any sound to the device, for tests.

Syncing can be tried without Google. Build with `--features fake`, start `cargo run -p euterpe-core --features fake --example
fake_drive`, and run two copies with `EUTERPE_CLOUD=http://127.0.0.1:9777` and different data folders. Such a copy
does not open the browser: it names the page as `ask.test` in the answer of `cloud`, and opening that signs it in. For the code on
a phone, `http://127.0.0.1:9777/agree` stands for the person's consent. For the real service see `release.md`.

## Playback

Two ways, chosen per song:

- **Direct:** the sound is decoded here. Equaliser, speed, crossfade, waveforms and gapless playback need this.
- **Official player:** YouTube's own embedded player, visible whenever it plays. With `official` on it is shown whole and nothing
  lies over it. Otherwise the song's cover stands in front for about four seconds after a start or a jump, and narrow places
  crop the sides of the picture.

If the service declines direct sound, the app uses the official player for an hour, then three, then twelve if it is declined again. It does not try to get
around that. Direct playback is not covered by YouTube's terms of service. A build for an app store should set
`official` to true and keep it there.

## Files of one's own

`core/src/files.rs` reads folders and tags, `core/src/sound.rs` opens the formats, `app/src/disk.rs` handles folders, dropping and "open with".
Files are never written to or moved.

A file is taken for a song of the catalogue when its name ends in the video's number, as in `Name [abcdefghijk].opus`, or when a tag
holds a link to it. Otherwise title, singer, kind of version and length (within 3 seconds) all have to agree with a song in the library.
Everything else becomes a song of its own whose number begins with `~`. Such songs are left out of syncing, and nothing is asked
of the service under that number. Before any other source is tried, a song with a file plays from the file.

An `.lrc` file with the same name supplies the lyrics; a picture inside the file, beside it or in its folder supplies the cover.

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
