# The Best Game Launcher

[![The Best Game Launcher trailer](https://img.youtube.com/vi/BtMmT3QrQI4/maxresdefault.jpg)](https://youtu.be/BtMmT3QrQI4)

[Watch the trailer](https://youtu.be/BtMmT3QrQI4)

A Windows launcher that brings together, in a single library, the games installed from your stores, the shortcuts you create and the games of your emulators. Everything stays on your PC: there is no account, no server of ours and no data collection.

## Features

- **Library:** detects Steam, Riot, Epic and Xbox games, and finds games installed outside the stores. It also shows the games in your Steam account that are not installed.
- **Emulators:** scans the folders you choose without changing anything in them, recognizes 36 consoles and dozens of emulators, and opens the game directly in full screen.
- **Game page:** description, screenshots, trailer, Steam achievements, notes, diary, PDF manual and play time.
- **Organization:** favorites, collections, automatic collections, saved views, status, badges and custom fields.
- **Mouse, keyboard and controller:** the selection follows the mouse pointer, and the arrows continue from where it stopped.
- **Full-screen mode:** controller, on-screen keyboard, screen saver and a random game picker.
- **Wishlist:** date and price on the Steam store, with release and sale notices.
- **Appearance:** colors, fonts, density, background images, and themes in folders or `.zip` files.
- **Extensions:** local programs that run when a game opens or closes. None runs unless you turn it on.
- Library **backup** in a single file, **portable version**, and interface in English and Portuguese.

## What it does not do

The project does not include games, ROMs, BIOS files, keys or emulators, and does not teach how to get them. It does not bypass DRM or copy protection either: each game opens through its own store or the emulator you installed. Only use copies you have the right to use.

## Install

Download the installer or the portable `.zip` from the [Releases](https://github.com/cbenato/the-best-game-launcher/releases) page. You need Windows 10 or 11 with WebView2, which already comes with Windows 11.

The installer is not signed, so Windows may show a warning when you open it. Each release includes `SHA256SUMS.txt` to check the downloads.

### Portable version

Extract the `.zip` anywhere and open the program. The empty `portable.txt` file beside it makes the launcher keep everything in the `data` folder, next to the program.

## Run and build

You need [Node.js](https://nodejs.org) 24 or newer and [Rust](https://rustup.rs) with the Visual Studio C++ tools.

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

Rust records the folder paths of the computer that builds the program. `release.ps1` replaces them with neutral names and stops if any is left, so always use it for anything you distribute.

## Publish a version

GitHub Actions tests and builds every push to `main` and every pull request. A version tag also creates a release:

1. Change the version in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, run `cargo check` to update `Cargo.lock`, and commit.
2. Create and push the tag, with the same version:

   ```powershell
   git tag v1.2.3
   ```

   ```powershell
   git push origin v1.2.3
   ```

3. Wait for the **Release** workflow. It creates a draft release with the installer, the portable `.zip`, the checksums and generated notes.
4. Review the draft on the Releases page and publish it.

You can also start the **Release** workflow by hand from the Actions tab. It uses the version in the project and creates the tag when you publish the draft.

### Sign the installer

No secret is required today. To sign, get a code signing certificate, store it as a repository secret, import it in the workflow before the build, and fill in `bundle.windows` in `src-tauri/tauri.conf.json` as described in the [Tauri guide](https://v2.tauri.app/distribute/sign/windows/).

## Optional keys

The launcher works without any key. With them, it finds more covers and information. Each person creates their own, for free, and pastes it into the app. Keys live in the Windows credential vault, never in files.

| Service | What for | Where to create | Where to paste |
| --- | --- | --- | --- |
| SteamGridDB | Covers, backgrounds and logos | steamgriddb.com, in the profile preferences | Settings > Images |
| IGDB, through Twitch | Info and covers for shortcuts and consoles | dev.twitch.tv/console | Settings > Images |
| Steam Web API | Full list of games in the account | steamcommunity.com/dev/apikey | Settings > Stores |

## Internet

The app uses the Steam store and image servers, GameTDB, libretro-database and libretro-thumbnails to get covers, info and trailers. SteamGridDB and IGDB are only used with your key. Requests carry the game's name or number. Those about your Steam account also carry your SteamID. Wishlist prices come from the Brazilian Steam store.

## Structure

- `core/`: the Rust core, with stores, emulators, covers, game info and the SQLite database.
- `src-tauri/`: the Tauri app and the Windows integration.
- `ui/`: the React and TypeScript interface. The English text is the key of each translation, and the Portuguese ones are in `ui/src/pt.ts`.
- `scripts/notices.mjs`: generates the dependency license file.

Published database migrations never change: add the next one in `core/src/db.rs`.

## License

[MIT](LICENSE). Dependencies have their own licenses, listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

The names and trademarks of stores, games, consoles and emulators belong to their owners. This project is not affiliated with any of them.
