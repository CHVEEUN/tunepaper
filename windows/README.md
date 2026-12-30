# Tunepaper for Windows

[한국어](README.ko.md)

The Windows version of [Tunepaper](../README.md): what's playing, your events, to-dos and GitHub pull requests on the desktop, over a blurred version of the album cover.

It has been tested on one Windows 11 PC with one display. Lyrics, calendar feeds, open at sign-in and several displays have not been tested on a real PC yet, so please report problems.

It uses the same pages as the Mac version (`../*.html`), built into one program written in Rust. `src/look.rs` and `src/lyrics.rs` are ports of `../Look.swift` and `../Lyrics.swift`; change them together, and the first also with `../background.html`.

## What differs from the Mac version

- **Music:** Spotify and other apps are both read from the Windows media controls.
- **Volume:** dragging the record changes Spotify in the Windows volume mixer, so the slider inside Spotify may not move with it. For other apps it changes the PC's volume.
- **Playlists:** Spotify has no official way to start a playlist from another Windows program, so the app opens the playlist and presses the play button on its page through Windows' accessibility interface. This works when Spotify is in Korean or English. Spotify's window stays out of the way if it was closed or minimised. If it only opens the playlist, press play there.
- **Events:** paste a calendar's iCal address (Google, Outlook, iCloud or any `https` calendar file). Read only. Addresses are stored encrypted with your Windows account.
- **Position:** cards start on the right, because Windows puts desktop icons on the left. If there are icons on the side with the cards, the cards move inwards to stay clear of them.
- **Font:** [Pretendard](https://github.com/orioncactus/pretendard) replaces Apple SD Gothic Neo, which only comes with Apple devices.

## Requirements

- 64-bit Windows 10 or 11 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/consumer/) (part of Windows 11)
- For the pull requests card: [GitHub CLI](https://cli.github.com), signed in with `gh auth login`

## Install

1. Download `Tunepaper-windows.zip` from the [releases page](https://github.com/CHVEEUN/tunepaper/releases) and extract it to a folder you will keep.
2. Open `Tunepaper.exe`. Keep `WebView2Loader.dll` next to it.

The program is not signed, so Windows may show "Windows protected your PC". You can compare the file with the checksum in the release notes, or build it yourself as described below.

To change the settings, use the gear next to the time or the icon in the taskbar corner. To update, quit from that menu and replace the files.

## Privacy

There is no account, analytics or server for this app. The app itself connects only to the calendar addresses you add, to `open.spotify.com` or `www.youtube.com` once when you add a playlist, to look up its name, to `lrclib.net` for lyrics, and to GitHub through `gh`. Lyrics are off at first. While they are on, the title, artist, album and length of the current song are sent to find them; for videos and other apps, only when the title looks like a song. It never reads or stores your GitHub token. The pages are drawn by Microsoft's WebView2 Runtime, which has its own [data and privacy terms](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy).

## Uninstall

Turn off open at sign-in if you use it, and quit from the menu. Then delete the program's folder and the two folders listed under Files. The first one holds your to-dos and playlists.

## Build

On Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
```

From Linux, with `gcc-mingw-w64-x86-64`: add `--target x86_64-pc-windows-gnu` and put `WebView2Loader.dll` from the build folder next to `tunepaper.exe`.

`cargo test` runs on any system. `tests/rules.py` makes the repeat rules that the calendar reader is checked against.

## Files

- `%APPDATA%\Tunepaper`: settings, to-dos, playlists, calendar addresses and a small copy of the last cover
- `%LOCALAPPDATA%\Tunepaper`: browser data, which can be deleted while the app is closed

## Licence

[MIT](../LICENSE). The program also includes other open-source software and fonts, listed with their licences in [THIRD-PARTY.txt](THIRD-PARTY.txt).
