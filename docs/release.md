# Release and automatic updates

The app looks for updates by itself, 12 seconds after it starts and every six hours: it asks for `latest.json`.

- **Computers** download a newer version in the background. It goes in when the person presses the line about it, or by itself
  once nothing has played and no window has been open for two minutes.
- **Android** says that there is one. The press downloads it, checks its signature and hands it to the system, which asks the
  person once more. The system accepts it only with the same signing certificate as the copy that is there.

The setting *Update automatically* turns the looking off. A copy that was built without a public key never asks.

## Once

1. Create the update key. Keep the private file and its password safe: without them no later update can be signed.

       ui/node_modules/.bin/tauri signer generate -w euterpe.key

2. In the repository settings under *Secrets and variables → Actions*:

   | Kind | Name | Value |
   |---|---|---|
   | Secret | `TAURI_SIGNING_PRIVATE_KEY` | content of `euterpe.key` |
   | Secret | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | its password |
   | Variable | `UPDATER_PUBKEY` | content of `euterpe.key.pub` |

3. For Android create a key store with `keytool -genkeypair -keystore euterpe.jks -alias euterpe -keyalg RSA -keysize 4096 -validity 10000` and add:

   | Kind | Name | Value |
   |---|---|---|
   | Secret | `ANDROID_KEYSTORE` | `euterpe.jks` as base64 |
   | Secret | `ANDROID_KEYSTORE_PASSWORD` | its password |
   | Variable | `ANDROID_KEY_ALIAS` | `euterpe` |

4. For syncing between devices, a Google project of your own at `console.cloud.google.com`:

   1. Create a project and enable the *Google Drive API*.
   2. Under *Google Auth Platform* choose *External*, fill in the name and address, and add the scope
      `https://www.googleapis.com/auth/drive.appdata`. Google counts it as not sensitive.
   3. Set the publishing status to *In production*. The console only allows it once *Branding* holds the addresses of a public home
      page and a privacy policy. Until then it says *Testing*: only accounts listed under *Test users* can sign in, and every
      sign-in ends after seven days.
      Both pages are in `site/public/`, written by `site/make.py`, and are published to `euterpe.omnicore-lab.dev` with
      `npx wrangler deploy` from `site/`. They have to be on one domain of your own, listed under *Authorised domains*. Update the policy whenever what is synced or which services are contacted changes.
      For the sign-in page to show the name, prove the domain in Google Search Console with a TXT record, then press
      *Verify branding* and *Publish branding*. The record has to stay.
   4. Create three clients in this project. They are expected to reach the same folder, which has to be tried with a real account:

      | Type | For | What to fill in |
      |---|---|---|
      | *Desktop app* | computers, which sign in through the browser | nothing |
      | *Android* | phones, which show the accounts they know | package `app.euterpe.player` and the SHA-1 of the signing certificate |
      | *TVs and Limited Input devices* | phones without Google's services, which show a code | nothing |

      `apksigner verify --print-certs <apk>` prints the SHA-1. With app signing by Google Play it is the one from the Play Console.
      The Android client is recognised by these two and appears nowhere in the program.

      Google's documentation lists `drive.appdata` for the code sign-in, but on 2026-12-26 `oauth2.googleapis.com/device/code`
      answered `invalid_scope` for it on a client a few minutes old, while `drive.file` was accepted. Ask again before relying on it.

   | Kind | Name | Value |
   |---|---|---|
   | Variable | `EUTERPE_GOOGLE_ID` | id of the desktop client |
   | Secret | `EUTERPE_GOOGLE_SECRET` | its secret |
   | Variable | `EUTERPE_GOOGLE_TV_ID` | id of the client for TVs |
   | Secret | `EUTERPE_GOOGLE_TV_SECRET` | its secret |

   They are read while the program is compiled. A copy built without them does not show syncing.

The repository has to be public, or `latest.json` has to be served from another address: installed copies carry no sign-in.

## Every version

1. Raise `version` in `app/tauri.conf.json`, `app/Cargo.toml` and `core/Cargo.toml`.
2. Tag the commit `v<version>` and push the tag. The workflow tests, builds, signs, writes `latest.json` and leaves a draft release.
3. Read the draft and publish it. Installed copies find it within six hours.

Without the keys in the repository the same can be done on one computer: build with a `--config` file that holds `createUpdaterArtifacts`,
the public key and the address, as `.github/workflows/release.yml` writes it, sign the Android package with `tauri signer sign`, write
`latest.json` with `.github/latest.py`, and add all of it to the release. The private key then never leaves that computer.

To try an update without publishing one, build two versions whose address is a file server on the same computer.
`dangerousInsecureTransportProtocol` allows `http` for it; an Android emulator reaches the computer at `10.0.2.2`.

On Windows `tauri build -- --config profile.release.package.euterpe.codegen-units=16` compiles the shell on all cores: 3 minutes in place of 8, 0.4 % larger.
Not for Android: with a setting for one package Cargo leaves the symbol table in, 4 MB of it.

The program files carry no Windows or macOS certificate yet. Until they do, both systems warn on first start.
Packages in `dist/` were built on one computer; the Android one is signed with the release key since 0.4.2. Copies up to 0.4.1 carry a debug key:
export the library, remove the old copy, install the new one and import. Later versions install over it.

## Google Play

Play asks for an app bundle (`tauri android build --aab`), a declaration for the media playback service with a short video,
and a privacy policy. Apps that play YouTube outside its own player have been refused; the setting *official player only*
exists for that case.

| Platform | State |
|---|---|
| Windows | Built and used on Windows 11 |
| macOS, Linux | Passes the compiler for `aarch64-apple-darwin` and `x86_64-unknown-linux-musl`, never linked or run |
| Android | See the README |
| iOS | Passes the compiler for `aarch64-apple-ios`; needs a Mac, an Apple developer account and a sign-in window of its own |

## First run on macOS and Linux

Written without such a computer at hand, so these come first:

1. The official player. There the page has the address `tauri://localhost`, and YouTube may refuse a frame whose page sends no web
   address (error 153). Direct playback does not depend on it. If it is refused, the page has to be served from a local web address.
2. macOS: the question for the microphone when a song is recognised, the Dock icon after the window was closed, the media keys.
3. macOS: programs are signed without a certificate, so the first start needs *System Settings > Privacy & Security > Open Anyway*.
4. Linux: the tray icon under GNOME needs an extension, and the AppImage carries GStreamer for the official player.
