# Architecture

Salt.er is a tray application written in Rust: one executable, no runtime to
install. Three crates keep the code that needs Windows separate from the code
that does not.

| Crate | Runs on | Responsibility |
| --- | --- | --- |
| `salter-core` | anywhere | wallhaven client, feed queries, downloads, settings, and the state behind every screen |
| `salter-ui` | anywhere | Layout, widgets, input, motion and accessibility; turns the state into drawing commands |
| `salter-app` | Windows | The window, Direct2D renderer, tray icon, and Windows services |

`xtask` holds the development tasks: packaging and the UI test.

## Layers

```mermaid
flowchart LR
    App["salter-app<br/>window, renderer, tray, services"] --> Ui["salter-ui<br/>frames, widgets, input"]
    Ui --> Core["salter-core<br/>state, wallhaven client, settings"]
    App --> Core
    Core -. Transport .-> App
    App --> Api[("wallhaven API<br/>and image host")]
    App --> Win["Windows APIs<br/>IDesktopWallpaper, Credential Manager,<br/>Run key, notification area"]
    App --> Gh[("GitHub Releases<br/>updates")]
```

Dependencies point one way. `salter-core` and `salter-ui` know nothing about
Windows. Where the core needs the platform it defines a trait, and `salter-app`
implements it: `Transport` (HTTP), `SecretStore` (the API key),
`SignInRegistration` (start with Windows) and `Platform` (the displays).

## One frame

The flyout has no retained tree of controls. Every frame is laid out from the
current state:

1. `Flyout::scene` runs the function of the current screen (`views/feed.rs`,
   `detail.rs` or `settings.rs`) with a `Frame`.
2. Widgets such as `Frame::button` push drawing `Command`s and a `Node` with
   the control's identity, name, kind and rectangle.
3. `Renderer::draw` runs the commands with Direct2D.
4. The nodes stay until the next frame. They receive the pointer, the keyboard
   focus and the requests of screen readers, and `access.rs` describes them to
   UI Automation through [AccessKit](https://accesskit.dev).

A frame is drawn only when something changed: input, a finished task, a
running transition, or a deadline such as the toast's. An idle flyout draws
nothing, and a hidden one releases its images and graphics memory after 20
seconds.

## State and tasks

`Shell` in `salter-core/model` owns the feed, the detail screen, the settings
and the toast. Its methods are synchronous and queue `Task`s:

1. A genre, order, filter or search changes the `Feed`, which cancels the
   query in flight and starts a new generation. `Selection::query` turns the
   selection into a `SearchQuery` (Nature is the tag `nature` in the general
   category; All is general plus anime; the people category is never used).
   Excluded tags are appended as `-tag` terms, ten one-word tags at most,
   because wallhaven has no quoting for multi-word exclusions.
2. The app runs the task on a worker thread, posts the `Outcome` back and
   wakes the message loop.
3. `Shell::finish` drops outcomes of older generations and appends the new
   wallpapers, skipping ids it already holds. Scrolling near the end queues
   the next page, one at a time. After **Refresh** on a sorted feed the pages
   come in a random order of the first twenty, with the items of each page
   shuffled.
4. **Set** queues a task that downloads the original file and passes it to
   `IDesktopWallpaper` for one or all displays; the outcome shows a toast.

Because the state has no threads and no drawing, its tests simply call methods
and hand back outcomes.

## Threads

- The UI thread runs the message loop, the state and the renderer. It never
  waits for the network or the disk, apart from the small settings file.
- The window procedure only queues events. They are handled when no system
  call is waiting for an answer, so handling one can never interrupt another.
- Searches, details and applying run on a short-lived thread each; four workers
  fetch and decode thumbnails, most urgent first. Images scrolled out of reach
  are released, and only their compressed files stay in memory for a while.
- The folder picker runs on its own thread, so the flyout keeps drawing.

## Network behavior

All requests go through WinHTTP, which uses the system's TLS and the user's
proxy settings and caches nothing on disk. API requests share these rules
(`wallhaven/client.rs`):

| Rule | Behavior |
| --- | --- |
| API key | `X-API-Key` is added when a key is stored |
| Rate limit | 45 requests per minute, shared by every request |
| HTTP 429 | Retried after `Retry-After` (10 s if absent, at most 60 s), up to twice |
| Timeout | 20 s per attempt; waiting for the two rules above does not count |

Image downloads have a 120 second deadline and no key, because images come
from another host. They are written to a temporary file and moved into place
when complete. Ids and URLs in responses are validated before they are used as
file names, fetched or opened in the browser (`wallhaven/json.rs`).

## Storage

| Data | Installed copy | Portable copy |
| --- | --- | --- |
| Settings | `%LOCALAPPDATA%\Salt.er\settings.json` | `data\settings.json` |
| Logs (daily, 7 kept) | `%LOCALAPPDATA%\Salt.er\logs\` | `data\logs\` |
| API key | Credential Manager, `Salt.er/wallhaven-api-key` | `data\api-key.bin`, encrypted for the Windows user |
| Wallpapers | `Pictures\Salt.er` by default | `data\wallpapers\` by default |
| Start with Windows | the user's `Run` registry key | the same, only while it is switched on |

A copy is portable when `portable.txt` sits next to the executable; see
`paths.rs`. Folders inside a portable copy are stored relative to it, so the
copy can be moved. `settings.json` never contains the API key. Windows itself
keeps a scaled copy of the current wallpaper in the user's profile, and graphics
drivers may keep a shader cache there; neither is under the app's control.

## The window

The flyout is a borderless popup without a surface of its own. Its contents
are a swap chain shown through system composition (`Windows.UI.Composition`),
above a thin acrylic made of the blurred desktop (`backdrop.rs`).

The window manager alone gives the window its rounded corners, one-pixel
outline and shadow (`Window::new`). Nothing inside the window draws an outline
or rounds its own corners. Two curves that are meant to be the same never
cover the same pixels, and light ones would show between them.

On Windows 10, which has no rounded windows, the flyout is square and draws
its own outline. Without composition, transparency or a graphics card it has an
opaque background.

## Packaging and updates

`cargo xtask pack` builds the executable, zips it with `portable.txt` as the
portable build, packs it with [Velopack](https://velopack.io), and writes
`SHA256SUMS.txt`. See [releasing.md](releasing.md) and
[ADR 0003](adr/0003-unsigned-unpackaged-distribution.md).

Velopack installs to `%LOCALAPPDATA%\Salt.er` and manages `current\`,
`packages\` and `Update.exe` there; the app's data files do not overlap with
them. The app always runs from `current\Salter.App.exe`, so the sign-in entry
survives updates.

An installed copy checks the GitHub releases at startup and every six hours and
downloads a newer stable release (`updates.rs`). It is applied without any user
action at whichever comes first:

- **The next start**, before any window exists and only once this process is
  the single running copy. The updater starts the new version in the same mode.
- **Exit** from the tray menu, without a restart.

Failures are only logged. A portable copy never checks for updates.

## Single instance

The first copy holds a named mutex. A second launch finds its window, passes on
the right to come to the front, asks it to open the flyout and exits. A
`--background` launch exits without opening it.
