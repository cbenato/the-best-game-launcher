# The Best Game Launcher

[![The Best Game Launcher trailer](https://img.youtube.com/vi/UVeO3LGB3yM/maxresdefault.jpg)](https://youtu.be/UVeO3LGB3yM)

[Watch the trailer](https://youtu.be/UVeO3LGB3yM)

A launcher for Windows, Linux and macOS that brings together, in a single library, the games installed from your stores, the shortcuts you create and the games of your emulators. Everything stays on your PC: there is no account, no server of ours and no data collection.

## Features

- **Library:** detects Steam, Riot, Epic and Xbox games, and finds games installed outside the stores. It also shows the games in your Steam account that are not installed.
- **Emulators:** scans the folders you choose without changing anything in them, recognizes 36 consoles and dozens of emulators, and opens the game directly in full screen.
- **Game page:** description, screenshots, trailer, Steam achievements, notes, diary, PDF manual, play time, and how long the game takes to beat (main story, extras and 100%) from IGDB, with a link to How Long To Beat.
- **Organization:** favorites, collections, automatic collections, saved views, status, badges and custom fields.
- **Mouse, keyboard and controller:** the selection follows the mouse pointer, and the arrows continue from where it stopped.
- **Full-screen mode:** controller, on-screen keyboard, screen saver and a random game picker.
- **Quick guide:** the main keys and controller buttons on one screen, from the top bar, Settings or Ctrl+K.
- **Close game:** the options menu of a running game ends it right away, along with everything it opened, without going through its exit screens. Progress that was not saved is lost.
- **PS button (Windows):** on a DualSense or DualShock 4, it brings the launcher to the front, ahead of Steam Big Picture and other launchers. The launcher must be open, which includes the system tray. **Windows + 1** does the same from the keyboard, and any other button can, by running the program with `--home`.
- **In-game overlay (Windows):** with a game opened by the launcher, the PS button or Windows + 1 first shows options over it: back to the game, its page, screenshot, close game, volume, processor, video card and memory use, controller battery, and controls for whatever is playing, such as Spotify or YouTube Music. Pressing it again opens the launcher in full screen. Click the song or volume bar to change it. Connect a YouTube Music account to pick recent playlists. Nothing is injected into the game; one in exclusive full screen minimizes, so prefer borderless. Each of them can be turned off in Settings > System.
- **Wishlist:** date and price on the Steam store, with release and sale notices.
- **Appearance:** colors, fonts, density, background images, and themes in folders or `.zip` files.
- **Extensions:** local programs that run when a game opens or closes. None runs unless you turn it on.
- Library **backup** in a single file, **portable version**, and interface in English and Portuguese.

## What it does not do

The project does not include games, ROMs, BIOS files, keys or emulators, and does not teach how to get them. It does not bypass DRM or copy protection either: each game opens through its own store or the emulator you installed. Only use copies you have the right to use.

## Install

Download the file for your system from the [Releases](https://github.com/cbenato/the-best-game-launcher/releases) page. Each release includes `SHA256SUMS.txt` to check the downloads.

| System | File | Needs |
| --- | --- | --- |
| Windows | `-setup.exe` (installer) or `-portable.zip` | Windows 10 or 11 with WebView2, which already comes with Windows 11 |
| Linux | `.AppImage` or `.deb` | 64-bit Intel/AMD, Ubuntu 22.04 or a distribution of the same age or newer |
| macOS | `.dmg` | Apple Silicon or Intel |

None of the packages is signed by a verified developer, so the system may show a warning:

- **Windows:** SmartScreen may ask for confirmation, and Smart App Control may block the installer.
- **Linux:** give the AppImage permission to run with `chmod +x`.
- **macOS:** right-click the app and choose **Open**. On recent versions, open it once and then use **Open Anyway** in System Settings > Privacy & Security. If macOS says the app is damaged, run `xattr -cr "/Applications/The Best Game Launcher.app"`.

### What changes on Linux and macOS

Windows is the main system, and the other two are new and less tested.

| Feature | Windows | Linux and macOS |
| --- | --- | --- |
| Steam | Yes | Yes |
| Epic, Riot and Xbox | Yes | No |
| Search for games outside the stores | Yes | Only the shortcuts added to Steam |
| Shortcuts | Programs, links and addresses | Programs with permission to run, macOS apps and addresses |
| Emulators | In the folders you choose | Also the ones installed on the system; Flatpak emulators are not recognized |
| Program icons as covers, run as administrator | Yes | No |
| Portable version | Yes | No |

On Linux, the global shortcut may not work under Wayland, keys need a keyring such as GNOME Keyring or KWallet, and trailers may not play in the AppImage.

### Portable version (Windows)

Extract the `.zip` anywhere and open the program. The empty `portable.txt` file beside it makes the launcher keep everything in the `data` folder, next to the program.

## Run and build

You need [Node.js](https://nodejs.org) 24 or newer and [Rust](https://rustup.rs) with the Visual Studio C++ tools on Windows, the Xcode command line tools on macOS or, on Linux, the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/#linux).

Install the interface dependencies:

```powershell
npm --prefix ui ci
```

Open in development mode:

```powershell
.\dev.ps1
```

Run the tests:

```powershell
npm --prefix ui test
```

```powershell
npm --prefix ui run build
```

```powershell
cargo test --workspace
```

Build the installer and the portable version, which go to `target\release\bundle`:

```powershell
.\release.ps1
```

On Linux and macOS, use `./release.sh`. Each system only builds its own packages.

Rust records the folder paths of the computer that builds the program. These scripts replace them with neutral names and stop if any is left, so always use them for anything you distribute.

## Publish a version

GitHub Actions tests every push to `main` and every pull request on Windows and Linux. A version tag also creates a release:

1. Change the version in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, run `cargo check` to update `Cargo.lock`, and commit.
2. Create and push the tag, with the same version:

   ```powershell
   git tag v1.2.3
   ```

   ```powershell
   git push origin v1.2.3
   ```

3. Wait for the **Release** workflow. It creates a draft release with the packages for the three systems, the checksums and generated notes.
4. Review the draft on the Releases page and publish it.

You can also start the **Release** workflow by hand from the Actions tab. Choosing one system only tests its packages. With all of them, on `main`, it uses the version in the project and creates the tag when you publish the draft.

### Sign the packages

No secret is required today. To sign on Windows, get a code signing certificate, store it as a repository secret, import it in the workflow before the build, and fill in `bundle.windows` in `src-tauri/tauri.conf.json` as described in the [Tauri guide](https://v2.tauri.app/distribute/sign/windows/). On macOS, signing and notarizing need an Apple Developer account: see the [macOS guide](https://v2.tauri.app/distribute/sign/macos/).

## Optional keys

The launcher works without any key. With them, it finds more covers and information. Each person creates their own, for free, and pastes it into the app. Keys live in the key vault of your system, never in files.

| Service | What for | Where to create | Where to paste |
| --- | --- | --- | --- |
| SteamGridDB | Covers, backgrounds and logos | steamgriddb.com, in the profile preferences | Settings > Images |
| IGDB, through Twitch | Info and covers for shortcuts and consoles, and time to beat for every game (kept for 30 days) | dev.twitch.tv/console | Settings > Images |
| Steam Web API | Full list of games in the account | steamcommunity.com/dev/apikey | Settings > Stores |

## Internet

The app uses the Steam store and image servers, GameTDB, libretro-database and libretro-thumbnails to get covers, info and trailers. SteamGridDB and IGDB are only used with your key. Requests carry the game's name or number. Those about your Steam account also carry your SteamID. Wishlist prices come from the Brazilian Steam store. YouTube Music is only contacted if you connect it or choose one of its playlists; its site runs in a window of its own, apart from the launcher's data.

## Structure

- `core/`: the Rust core, with stores, emulators, covers, game info and the SQLite database.
- `src-tauri/`: the Tauri app and the integration with each system.
- `ui/`: the React and TypeScript interface. The English text is the key of each translation, and the Portuguese ones are in `ui/src/pt.ts`.
- `scripts/notices.mjs`: generates the dependency license file.

Published database migrations never change: add the next one in `core/src/db.rs`.

## License

[MIT](LICENSE). Dependencies have their own licenses, listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

The names and trademarks of stores, games, consoles and emulators belong to their owners. This project is not affiliated with any of them.
