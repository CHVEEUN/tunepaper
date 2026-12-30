# Tunepaper

[한국어](README.ko.md)

A Mac desktop that shows what's playing, today's events, your to-dos and your GitHub pull requests, over a blurred version of the album cover.

![Tunepaper with example data](docs/desktop.jpg)

![The month view with example data](docs/calendar.jpg)

There is also a [Windows version](windows/README.md).

## Features

- **Music:** shows and controls the Spotify app on this Mac. When Spotify isn't playing, it shows other apps that report to macOS Now Playing, such as YouTube or YouTube Music in a browser. Ordinary videos appear too.
- **Volume:** drag the record beside the cover up or down. It changes Spotify's own volume, or the Mac's volume for other apps.
- **Playlists:** paste links to Spotify or YouTube playlists, albums or artists, then pick one with the list button in the player. Spotify plays it in its app; YouTube opens in your browser, where you may have to press play. YouTube artists and channels only open their page.
- **Lyrics:** off at first; turn them on in settings. Shows the current line and the next one below the player when [LRCLIB](https://lrclib.net) has timed lyrics for the song. Ordinary videos have none.
- **Events:** shows every account in the Calendar app, read only. "Expand" opens a month or week view.
- **To-dos:** a short list you can add to and check off.
- **Pull requests:** shows review requests and pull requests you opened, and refreshes every five minutes. Click one to open it in your browser.
- **Background:** uses the album cover, colours that follow the time of day, or your own wallpaper. It changes slowly with the song, on every display at once. Text turns dark on bright covers so it stays readable.
- **Displays:** the background covers every display. Choose which one shows the time, music and cards; if you unplug it, they move to the main display until it returns.
- **Languages:** Korean when your Mac is set to Korean, English otherwise. Restart the app after changing the language.

To change the background, position, display, lyrics, cards, calendars and open at login, use the gear next to the time or the sun icon in the menu bar.

## Requirements

- macOS 14 or later
- To install with Homebrew or from source: Xcode command line tools (`xcode-select --install`)
- For the pull requests card: [GitHub CLI](https://cli.github.com), signed in with `gh auth login`

## Install

### Download

1. Download [Tunepaper-1.3.0.dmg](https://github.com/CHVEEUN/tunepaper/releases/download/v1.3.0/Tunepaper-1.3.0.dmg).
2. Quit Tunepaper from its menu if it is running.
3. Open the file, drag Tunepaper to Applications and open it from there.

The app is signed and notarized by Apple, and runs on Apple silicon and Intel Macs. To update, do the same with the newer file and replace the old app.

### With Homebrew

```bash
brew install CHVEEUN/tap/tunepaper
```

Homebrew builds the app on your Mac. If it says your Command Line Tools are too outdated, update them in System Settings > General > Software Update first.

- **Open:** run `tunepaper`
- **Update:** quit the app from its menu, run `brew update` and `brew upgrade tunepaper`, then open it again
- **Remove:** quit the app from its menu, then run `brew uninstall tunepaper`

### From source

Download the source, open Terminal in its folder and run:

```bash
bash build.sh
```

This builds the app on your Mac, puts it in `~/Applications/Tunepaper.app` and opens it.

## Permissions

macOS asks for these when they are first needed. It may ask again after you rebuild the app.

- **Calendars:** to show your events. The app never changes them.
- **Control of Spotify:** to read the current song and to play, pause, skip, shuffle, change its volume and start a playlist.
- **Control of your browser:** only when YouTube is playing with a small cover. The app looks for the matching YouTube tab so it can show a sharper one. If you refuse, the small cover stays. Works in Chrome, Safari, Edge, Brave, Arc and Vivaldi.

## Privacy

There is no account, analytics or server for this app. It connects only to:

- `i.scdn.co`, for Spotify album covers
- `i.ytimg.com`, for YouTube thumbnails
- `open.spotify.com` or `www.youtube.com`, once when you add a playlist, to look up its name
- `lrclib.net`, for lyrics: the title, artist, album and length of the current song. For videos, only when the title looks like a song. Nothing is sent while lyrics are off
- GitHub, through `gh`, for your pull requests. The app never reads or stores your GitHub token.

From browser tabs, it takes only the address and title of YouTube videos and stores neither. To-dos are kept in `~/Library/Application Support/Tunepaper/todos.json` and playlists in `playlists.json` next to it, without the tracking part of the link. Settings and a small copy of the last cover are kept in the app's preferences on this Mac.

## Known limits

Apple has no public API for reading what other apps are playing, so Tunepaper uses [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter), which relies on a private framework. A macOS update may break this. Spotify doesn't depend on it.

## Uninstall

Turn off open at login if you use it, and quit from the menu. Then delete:

- `Tunepaper.app` in Applications if you downloaded it, or `~/Applications/Tunepaper.app` if you built it from source. If you used Homebrew, run `brew uninstall tunepaper` instead
- `~/Library/Application Support/Tunepaper`, which holds your to-dos and playlists

To remove the settings as well, run `defaults delete local.tunepaper`.

## Licence

Tunepaper is available under the [MIT licence](LICENSE). It includes:

- [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter) v0.9.1 (commit `ca788dc4375c50433e64c7891a8002eda2018a3d`), [BSD 3-Clause](vendor/mediaremote-adapter/LICENSE)
- [Ballet](https://github.com/Omnibus-Type/Ballet) font, copyright 2020 The Ballet Project Authors, [SIL Open Font License 1.1](fonts/OFL.txt)

Tunepaper is not affiliated with Spotify, YouTube, GitHub or Apple.
