<p align="center">
  <img src="docs/assets/brand/logo-animated.svg" alt="Salt.er logo: a glass panel with a wallpaper feed scrolling inside" width="128" height="128">
</p>

<h1 align="center">salt.er</h1>

<p align="center">
  A minimal Windows tray app for finding and setting wallpapers from
  <a href="https://wallhaven.cc">wallhaven</a>.
</p>

<p align="center">
  <a href="https://github.com/tampleer981/salt.er/actions/workflows/ci.yml"><img src="https://github.com/tampleer981/salt.er/actions/workflows/ci.yml/badge.svg?branch=main&event=push" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/tampleer981/salt.er" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4" alt="Platform: Windows 10 and 11">
</p>

<p align="center">
  <img src="docs/assets/screenshots/hero.png" alt="The Salt.er flyout open above the Windows taskbar, next to the desktop wallpaper it set" width="720">
</p>

Salt.er lives in the notification area. Click the tray icon, pick a wallpaper,
and it is on your desktop. There is no main window, no account and no
background activity beyond the tray icon. It is one small program, written in
Rust: about 45–90 MB of RAM while the flyout is open, a few megabytes while it
is hidden.

## Features

### Browse

Four feeds: **Toplist** (the best of the last month), **Latest**, **Hot** and
**Random**. Thumbnails load as you scroll. The refresh button shuffles the
current feed: its first pages arrive in a random order, and so do the
wallpapers on each page.

### Genres

Jump to **All**, **Nature**, **Anime**, **Space**, **City**, **Architecture**,
**Abstract**, **Cars** or **Minimal** with one click. Genres combine with every
feed.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/genre-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/genre-light.png">
    <img src="docs/assets/screenshots/genre-light.png" alt="The Nature genre selected in the Salt.er flyout" width="360">
  </picture>
</p>

### Search and filters

Press <kbd>Ctrl</kbd>+<kbd>K</kbd> to search by keyword. Narrow the results by
aspect ratio (16:9, 21:9, or vertical 9:16), by resolution (at least your
display's native resolution, at least 4K, or any), and by dominant color.

Exclude tags you never want to see: type a tag under **Exclude** in the filters
panel and press <kbd>Enter</kbd>, or right-click a tag in a wallpaper's preview.
Up to ten one-word tags are kept between sessions; remove one with its **×**.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/search-filters-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/search-filters-light.png">
    <img src="docs/assets/screenshots/search-filters-light.png" alt="Searching for mountains in Salt.er with the filters panel open, the 4K resolution selected and the people tag excluded" width="360">
  </picture>
</p>

### Preview and set

Point at a thumbnail and click **Set** to apply it right away, or open a
wallpaper to see its tags and author first and to choose one display. The image
is downloaded at full resolution to your download folder.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/feed-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/feed-light.png">
    <img src="docs/assets/screenshots/feed-light.png" alt="The Set button on the wallpaper under the pointer" width="360">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/detail-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/detail-light.png">
    <img src="docs/assets/screenshots/detail-light.png" alt="The Salt.er preview of a wallpaper with the choice of display to apply it to" width="360">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/applied-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/applied-light.png">
    <img src="docs/assets/screenshots/applied-light.png" alt="The Salt.er flyout confirming that the wallpaper was applied" width="360">
  </picture>
</p>

### Light and dark

Salt.er follows the Windows app theme, or you can force light or dark in
Settings.

<p align="center">
  <img src="docs/assets/screenshots/genre-light.png" alt="The Nature genre, Toplist order, in the light theme" width="260">
  <img src="docs/assets/screenshots/genre-dark.png" alt="The Nature genre, Toplist order, in the dark theme" width="260">
</p>

### Settings

Choose the download folder, start Salt.er with Windows, set the theme, add an
optional wallhaven API key, and choose which content purity levels to browse.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/settings-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshots/settings-light.png">
    <img src="docs/assets/screenshots/settings-light.png" alt="The Salt.er settings: API key, content purity, download folder, start with Windows and theme" width="360">
  </picture>
</p>

## Install

Salt.er supports Windows 10 (version 2004 or later) and Windows 11, on x64 and
ARM64.

| Resource | Typical use |
| --- | --- |
| Download | About 1 MB portable, 11 MB with the installer |
| Memory, flyout open | 45–90 MB, depending on how far you scroll; your graphics driver may add to it |
| Memory, flyout hidden | 25 MB after sign-in, a few MB 20 seconds after the flyout was closed |
| Processor | Nothing while hidden, next to nothing while open |

### Installer (recommended)

1. Download `Salt.er-win-x64-Setup.exe` (or the `arm64` build) from
   [Releases](https://github.com/tampleer981/salt.er/releases).
2. Run it. Salt.er installs for your user, needs no administrator rights, and
   starts in the tray.

The installed app updates itself (see [Updates](#updates)).

### Portable ZIP

Download `Salt.er-<version>-win-<arch>-portable.zip` from
[Releases](https://github.com/tampleer981/salt.er/releases), extract it into a folder of
its own, and run `Salter.App.exe`.

A portable copy keeps everything inside that folder: settings, logs, the API key
and downloaded wallpapers all go to `data`. It writes nothing to `AppData` or
your other folders, so you can move it, carry it on a USB drive, or simply
delete it (switch off **Start with Windows** first). Keep `portable.txt` next to
the program; it is what makes the copy portable.

It never updates itself. To update, replace `Salter.App.exe` with the one from a
newer ZIP and keep `data`.

### winget

Planned. This section will show the command once the package is published.

### SmartScreen

Releases are not code-signed yet, so Windows may show **Windows protected your
PC** the first time you run the installer or the app. This is expected for
unsigned software.

1. Select **More info**.
2. Select **Run anyway**.

To confirm the download is the file that was published, compare its SHA-256
hash with the entry in `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\Salt.er-win-x64-Setup.exe -Algorithm SHA256
```

### Updates

An installed Salt.er updates itself silently, with nothing to click. It checks
GitHub Releases at startup and every six hours, downloads a newer stable release
in the background, and applies it the next time Salt.er starts (after a restart
or sign-in it comes back on the new version) or when you exit it from the tray
menu. Failures are logged and never interrupt you. The portable ZIP does not
check for updates.

## Usage

| Action | Result |
| --- | --- |
| Click the tray icon | Open or close the flyout |
| Right-click the tray icon | Open the menu: Open, Settings, Exit |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Focus the search box |
| <kbd>Esc</kbd> | Go back one level; at the feed, hide the flyout |
| Hover a thumbnail, click **Set** | Set it as the wallpaper right away |
| Click a thumbnail | Open the preview |
| <kbd>Tab</kbd> and the arrow keys | Reach everything without a mouse |

The flyout also closes when it loses focus. Choose **Exit** in the tray menu to
quit.

## Configuration and data

| Content | Installed | Portable |
| --- | --- | --- |
| Settings | `%LOCALAPPDATA%\Salt.er\settings.json` | `data\settings.json` |
| Logs, the last 7 days | `%LOCALAPPDATA%\Salt.er\logs\` | `data\logs\` |
| Wallpapers, by default | `%USERPROFILE%\Pictures\Salt.er\` | `data\wallpapers\` |
| API key | Windows Credential Manager | `data\api-key.bin`, encrypted |

Wallpapers are saved as `wallhaven-<id>.<ext>`. Change the folder in Settings.
**Start with Windows** adds one entry to your user's startup list, in a portable
copy too, and removes it when you switch it off.

### API key

A wallhaven API key is optional. Without one, Salt.er shows safe-for-work
wallpapers only and every other feature works. wallhaven requires a key for
Sketchy and NSFW content; create one in your
[wallhaven account settings](https://wallhaven.cc/settings/account), paste it
into Settings, and choose the purity levels to include. The key is stored in
Windows Credential Manager, never in `settings.json` or the logs, and is sent
only to wallhaven. A portable copy encrypts it for your Windows account; on
another computer you enter it again.

wallhaven limits each user to 45 API requests per minute. Salt.er stays under
that limit and honors `Retry-After` when wallhaven asks it to slow down.

### Privacy

Salt.er has no telemetry and no account. Its requests go directly to
`wallhaven.cc` (search and thumbnails) and, for updates in an installed copy,
to GitHub. Nothing is sent to the author. Uninstalling an installed copy
also deletes the API key from Windows Credential Manager and the start with
Windows entry.

## Non-goals

Salt.er stays small on purpose. These are not planned:

- Automatic wallpaper rotation or scheduled changes
- Slideshows
- Favorites, collections or history
- Lock screen wallpapers
- Sources other than wallhaven

## Building from source

Salt.er is written in Rust. With [Rust](https://rustup.rs) and the Visual Studio
C++ build tools installed, `cargo run -p salter-app` starts it. See [docs/development.md](docs/development.md) for the build, test
and packaging commands, and [docs/architecture.md](docs/architecture.md) for
how the code is organized.

## Contributing

Bug reports, fixes and focused improvements are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first, and open an issue before starting
anything large. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report
security problems as described in [SECURITY.md](SECURITY.md).

## Acknowledgements

Salt.er is inspired by the minimal approach of pap.er
for macOS. Wallpapers come from [wallhaven](https://wallhaven.cc) and belong to
their authors; each wallpaper's page links to its source.

## Disclaimer

Salt.er is an independent project. It is not affiliated with, endorsed by, or
sponsored by wallhaven.cc or pap.er.

## License

[MIT](LICENSE)
