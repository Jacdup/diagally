# Get diagally

## Windows app ZIP

If a maintainer has prepared a Windows build, you can skip the build tools.

1. Sign in to GitHub. Open [Build Windows app](https://github.com/Jacdup/diagally/actions/workflows/windows.yml) and select a successful run for the branch you want.
2. Under **Artifacts**, download **diagally-windows-x64**. [GitHub’s download guide](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/download-workflow-artifacts) shows where to find it.
3. Extract the ZIP, open `diagally.exe` and [try Demo](user-guide.md#try-it-without-a-car). Windows needs the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

These are on-demand test builds. If none is available or the download has expired, use the source ZIP below.

## Ubuntu 24.04 x64

1. Sign in to GitHub and open [Build Linux app](https://github.com/Jacdup/diagally/actions/workflows/linux.yml). Choose a successful run for your branch.
2. Download **diagally-linux-x64** under **Artifacts** and extract the ZIP.
3. Open a terminal in the extracted folder and run `sudo apt install ./diagally_*_amd64.deb`. Launch **diagally** from the applications menu and [try Demo](user-guide.md#try-it-without-a-car).

If no build is available, follow the source instructions below. To build a [Debian package](https://v2.tauri.app/distribute/debian/) locally on Ubuntu 24.04, run `npm run build:deb` in the repository root. The package appears in `target/release/bundle/deb/`.

## Prerequisites

For a source build, install the [desktop prerequisites for your system](https://v2.tauri.app/start/prerequisites/), [stable Rust](https://rustup.rs/) and [Node.js LTS](https://nodejs.org/en/download) with npm.

| System | Desktop tools |
| --- | --- |
| Windows | Microsoft C++ Build Tools with **Desktop development with C++**, WebView2 and the default MSVC Rust toolchain |
| Ubuntu | Install the [Debian packages for Tauri](https://v2.tauri.app/start/prerequisites/#linux), including WebKitGTK 4.1. |
| macOS | Install Xcode Command Line Tools with `xcode-select --install`. This platform is outside the automated tests. |

## Source ZIP

1. On GitHub, select **Code → Download ZIP**. Extract all files to a writable folder.
2. On Windows, double-click **Build and run.cmd**. Alternatively, open a new terminal in the folder containing `Cargo.toml` and run `npm start`. In Windows PowerShell you can use `npm.cmd start`.
3. Stay online during the first build. It can take several minutes. When the window opens, follow the [user guide](user-guide.md).

To build without starting the app, run `npm run build` in the same folder. Both commands install the locked dependencies, build the interface and embed it in the desktop executable.

For versioned reports, build from a full Git checkout with tags. The interface build uses `git describe --tags --long` to include the latest reachable tag and the number of commits since that tag. For example, 58 commits after `v1.0.0`, the report shows **Diagally v1.0.0-58**. A tagged commit ends in `-0`. Builds from source ZIPs without Git metadata show **Diagally version unavailable** below the report title.

**Next time**, open `target/release/diagally.exe` on Windows or run `./target/release/diagally` on Linux or macOS. No development server is needed. If you set `CARGO_TARGET_DIR`, look under its `release` folder.

If a tool is missing, check `node --version`, `npm --version` and `cargo --version` in a new terminal. A Windows error mentioning `link.exe` usually means the C++ tools are missing.

## Development

Run from the repository root. Close any development server before reinstalling dependencies.

```sh
npm run ui
npm --prefix app run check
npm --prefix app test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For live reload, run `npm run tauri dev` or the optimised `npm run release` inside `app` after installing dependencies. See [database tests](../crates/diag/tests/real_database.rs), [hardware checks](hardware-validation.md), [translations](translating.md), [database tools](database-tools.md) and [system checks](systems.md).

Maintainers can [run the Windows workflow manually](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow) once it is on the default branch. It produces a downloadable test ZIP without creating a GitHub release.

The Linux workflow runs only on manual dispatch. It installs the package and checks for the connection screen on a virtual display before uploading the test build.

## Credits and licensing

Diagally's code is licensed under [GPL-3.0-or-later](../LICENSE). It ports the protocol and database logic of [DDT4All](https://github.com/cedricp/ddt4all) (GPL-3.0-or-later) to Rust. See the [porting notes](not-ported.md) and [distribution notices](../NOTICE.md) for adaptations, data sources and outstanding questions.

The ELM327 implementation includes work derived from [PyRen](https://gitlab.com/py_ren/pyren) through ddt4all. The December 2026 review found no PyRen licence statement. The maintainer is proceeding with the existing implementation on the assumption that it can be used as is. Permission to redistribute the PyRen-derived portions remains unverified.

OBD trouble codes come from [OBDex](https://github.com/foerbsnavi/obdex) (CC0-1.0). The [live-data catalogue and its English labels](pids.md#data-and-attribution) adapt OBDb data under CC BY-SA 4.0.

The Windows ZIP includes `LICENSE`, `NOTICE.md` and `SOURCE.txt` beside the executable. The Debian package installs them in `/usr/share/doc/diagally/`. The build workflows verify the packaged files against the checkout and record the source commit in `SOURCE.txt`. Packaging from Git requires a clean checkout. Use `git status` to check for staged, unstaged or untracked files before running `npm run build:deb`. A local build from an unversioned source folder identifies that limitation in the file.
