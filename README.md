<p align="center">
  <img src="src-tauri/icons/icon.png" alt="Papercut App Icon" width="96" height="96">
</p>

# Papercut

| Description |  |
|-------------|--------------|
| Latest Release | [![Latest release](https://img.shields.io/github/v/release/muhannadnouri/papercut.io?logo=github&color=6366f1)](https://github.com/muhannadnouri/papercut.io/releases/latest) |
| CI Build | [![CI](https://github.com/muhannadnouri/papercut.io/actions/workflows/ci.yml/badge.svg)](https://github.com/muhannadnouri/papercut.io/actions/workflows/ci.yml) |
| UI | [![React](https://img.shields.io/badge/React-19-20232A?logo=react&logoColor=61DAFB)](https://react.dev/) |
| Application Framework | [![Tauri + Rust](https://img.shields.io/badge/Tauri_+_Rust-2.x_\|_1.90+-24C8DB?logo=tauri&logoColor=white)](https://v2.tauri.app/) |
| License | [![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE.md) |
| Dependency License Compliance | [![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io.svg?type=shield&issueType=license)](https://app.fossa.com/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io?ref=badge_shield&issueType=license) |
| Security Analysis | [![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io.svg?type=shield&issueType=security)](https://app.fossa.com/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io?ref=badge_shield&issueType=security) |
| Codebase Wiki | [![Ask DeepWiki](https://img.shields.io/badge/Ask-DeepWiki-blue)](https://deepwiki.com/muhannadnouri/papercut.io) |
| **Homepage** | 👉 [https://trypapercut.app](https://trypapercut.app) 👈 |
| Backup | [Netlify](https://trypapercut.netlify.app) |
| Android | [![Download for Android](https://img.shields.io/badge/Download-Android-3DDC84?logo=android&logoColor=white)](https://trypapercut.netlify.app/#downloads-title) |
| iOS / iPadOS | [![Download on the App Store](https://img.shields.io/badge/Download-App_Store-000000?logo=apple&logoColor=white)](https://apps.apple.com/app/id6787487788) |
| macOS | [![Download for macOS](https://img.shields.io/badge/Download-macOS-000000?logo=apple&logoColor=white)](https://trypapercut.netlify.app/#downloads-title) |
| Linux | [![Download for Linux](https://img.shields.io/badge/Download-Linux-FCC624?logo=linux&logoColor=black)](https://trypapercut.netlify.app/#downloads-title) |
| Windows | [![Download for Windows](https://img.shields.io/badge/Download-Windows-0078D4?logo=windows11&logoColor=white)](https://trypapercut.netlify.app/#downloads-title) |



Papercut is an offline reader for searching, reading, and listening to HTML, EPUB, PDF, plain-text, and Markdown collections. It is built with Tauri, React, Vite, PDF.js, Pagefind, SQLite FTS, Tesseract.js OCR, and native sherpa-onnx TTS.

Bundled starter HTML documents are indexed at build time with Pagefind. User-imported HTML, EPUB, PDF, TXT, and Markdown documents are normalized and indexed incrementally into a local SQLite FTS database in Tauri app data, so imports do not require rebuilding the app. PDFs with embedded text are indexed immediately; image-only and hybrid pages can be recognized on demand in English or Arabic with bundled, on-device OCR. The relevant search providers are queried together, with user-library and starter-document results labelled separately. Reading, search, library organization, OCR, audiobook playback, and local library transfer work without an account or server connection. Optional native TTS models and the Linux SILMA runtime require a one-time download before they can run offline.

## Highlights

- Import up to 500 HTML, EPUB, PDF, TXT, or Markdown files at once, paste plain text directly into a searchable local document, drop files onto the desktop Library, or open supported files with an installed desktop, Android, or iOS build — including exported `.papercut-audiobook` bundles; desktop builds can also import one folder.
- Make image-only and hybrid PDF pages searchable and speakable with resumable, offline English or Arabic OCR.
- Scan multi-page documents or import existing photos on supported Android devices while retaining the original pages in a canonical PDF.
- Search uploaded and bundled starter documents together, with authoritative uploaded-document counts, scoped filters, and source-linked exact-phrase evidence.
- Browse cover-based Gallery or compact List views, edit document metadata, organize folders, and filter by saved audio or bookmarks.
- Read with format-appropriate viewers, in-document Find, semantic bookmarks, and responsive reflowable-document appearance controls.
- Generate, resume, play, import, and export saved audiobooks with native offline TTS and background mobile playback.
- Select which uploaded documents and saved audiobooks to transfer directly between Papercut devices or through a portable transfer file.
- Use localized app chrome in English, Arabic, Simplified Chinese, French, Hindi, Italian, Brazilian Portuguese, and Spanish, including right-to-left layout support.

## Prerequisites

| Tool  | Minimum Version | Recommended Version |
|-------|-----------------|---------------------|
| Node  | >= 22.13.0      | 22.22.1             |
| npm   | >= 10.9.0       | 10.9.4              |
| Rust  | >= 1.90         | Current stable      |
| Cargo | >= 1.90         | Current stable      |

<details>
<summary><strong>Platform setup details</strong></summary>

### Install Node.js

**Linux / macOS** — using [nvm](https://github.com/nvm-sh/nvm) (recommended):

```bash
nvm install 22
nvm use 22
```

**Windows** — using [nvm-windows](https://github.com/coreybutler/nvm-windows) (recommended):

```powershell
nvm install 22.22.1
nvm use 22.22.1
```

Or install directly from the [Node.js download page](https://nodejs.org/en/download).

### Install Rust

**Ubuntu/Debian/Mint:**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Arch-based (CachyOS, Manjaro, etc.):**

```bash
sudo pacman -S rustup
rustup default stable
```

> If using fish shell, the Cargo bin directory is already on your PATH via the system rustup package. Verify with `rustc --version`.

**Windows:** download and run [rustup-init.exe](https://www.rust-lang.org/tools/install). Choose the default `stable-x86_64-pc-windows-msvc` toolchain. Open a new terminal after install so `cargo` and `rustc` are on `PATH`.

### System Dependencies (Linux)

Tauri requires the following system libraries. Refer to the Tauri [documentation](https://v2.tauri.app/start/prerequisites/#linux) for full details.

**Debian-based (Ubuntu,Mint etc.):**

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential clang libclang-dev cmake libvulkan-dev glslc spirv-headers curl wget file libssl-dev libxdo-dev patchelf gstreamer1.0-plugins-base gstreamer1.0-plugins-good
```

**Arch-based (CachyOS, Manjaro, etc.):**

```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel clang cmake vulkan-headers vulkan-icd-loader shaderc spirv-headers curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool patchelf gst-plugins-base gst-plugins-good
```

### System Dependencies (macOS)

Tauri on macOS uses the system WebKit (WKWebView) bundled with the OS, so there are no WebKitGTK/GTK-style system packages to install. Only the Xcode Command Line Tools are required:

```bash
xcode-select --install
```

The Rust toolchain (above) and Node.js (above) cover the rest. Native sherpa-onnx TTS dylibs are downloaded automatically during the build and bundled into the `.app` via Tauri resources, so no manual library setup is needed.

### Android Prerequisites

Required to build the Android APK:

| Tool | Required version |
| --- | --- |
| Java (JDK) | 17 |
| Android SDK | Platform 36, Build Tools 35.0.0 |
| Android NDK | 30.0.16248370 |

**Install Java 17:**

The Android build scripts can prepare a repo-local Eclipse Temurin JDK 17 automatically. This is useful in sandboxed editor environments where system package managers are not available:

```bash
npm run prepare:jdk
```

The local JDK is extracted to `src-tauri/tts/runtime/jdk/temurin-17`, which is ignored by git. The fallback archive is pinned to Eclipse Temurin 17.0.19+10 and verified with SHA-256 before extraction. The helper downloads through a temporary file and only promotes the archive after a completed fetch, so interrupted downloads do not leave a partial archive in place. `npm run android:apk` and `npm run android:apk:native-tts` set `JAVA_HOME` to this local JDK automatically when no external `JAVA_HOME` is available.

System JDK installs also work:

```bash
# Ubuntu/Debian
sudo apt install openjdk-17-jdk

# Arch-based
sudo pacman -S jdk17-openjdk
```

**Install Android SDK and NDK:**

Install [Android Studio](https://developer.android.com/studio) (recommended) or the command-line tools only. Then install the NDK via SDK Manager:

```bash
sdkmanager "ndk;30.0.16248370" "platforms;android-36" "build-tools;35.0.0"
```

CI and release workflows explicitly pass `packages: platform-tools` to
`android-actions/setup-android`. Its default also requests the obsolete `tools`
package, which can fail SDK setup even after all licenses are accepted.

**Install Rust Android targets** (one-time):

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

**Set required environment variables:**

```bash
export ANDROID_HOME=$HOME/Android/Sdk
export NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
```

### System Dependencies (Windows)

Tauri on Windows needs two things beyond Node and Rust:

1. **Microsoft Visual Studio C++ Build Tools** — required for the MSVC linker used by Rust. Install from the [Visual Studio Build Tools page](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and select the "Desktop development with C++" workload.
2. **Microsoft Edge WebView2 Runtime** — the renderer Tauri uses. Preinstalled on Windows 11 and up-to-date Windows 10. If missing, install the [Evergreen Bootstrapper](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).

Refer to the Tauri [Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows) for full details.

</details>

## Getting Started

See the [script command map](scripts/README.md) for build/check entry points,
when to use them and their toolchain requirements.

### Install dependencies

```bash
npm install
```

### Development

See [code style, private naming and editor setup](docs/development-style.md) for
ESLint save actions, focused formatting commands and the incremental rollout.

```bash
npm run tauri:dev
```

This starts the Vite dev server and launches the Tauri desktop window with hot reload. On Linux and macOS it automatically prepares the native TTS resource directory and reuses the native TTS ONNX Runtime, so no separate ONNX Runtime setup is required. Bundled-document search requires a built Pagefind index, so bundled search is only available after `npm run build`. Runtime uploaded-document search works inside the Tauri app after documents are imported.

Desktop development enables native translation by default, using the same backend as the standard package for each platform. On Linux, install the Vulkan dependencies listed above. On Windows x64, run `./scripts/desktop/setup-windows-vulkan.ps1` from a Visual Studio Developer PowerShell before building or starting development in that session. Use a short checkout or Cargo target path for native shaders. Download a model through Translation Setup before starting a translation.

Run the focused frontend unit tests with:

```bash
npm test
```

Run `npm run smoke:desktop` for the ten built-app checks covering Library reopen, search, bookmarks, audiobook import recovery and saved playback controls. See the [local prerequisites and failure reports](docs/desktop-smoke-e2e.md#running-the-reading-journey). To check both Linux and Windows before opening a PR, [dispatch the desktop-smoke CI scope on your pushed branch](docs/desktop-smoke-e2e.md#run-on-a-pushed-branch). The [owner checklist](docs/bug-squash-smoke-tests.md#desktop-smoke-coverage) identifies which manual checks a passing build covers.

Run the Rust library tests with the committed dependency lockfile:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
```

Pull-request CI runs linting, the frontend tests and production build, the
model-free SILMA worker self-test, and the Rust library tests. Content-only
changes under `docs/` or `site/`, Markdown-only changes, release notes, and
funding metadata skip that runner-heavy job; the lightweight change detector
still reports so required checks do not remain pending.

The [dependency alert triage](docs/library-transfer.md#remaining-dependency-alerts)
records the remaining minimatch, GLib and rand findings, their actual dependency
paths, and the conditions for revisiting them. Passing CI is not a claim that all
security alerts are resolved.

<details>
<summary><strong>Production, release, Android, TTS, and browser builds</strong></summary>

### Production build

```bash
npm run desktop
```

Production packaging derives its diagnostic build revision from the checkout.
For exported sources without `.git`, supply `PAPERCUT_BUILD_REVISION` from the
matching release metadata; see the [source-revision contract](docs/android-production-packaging.md#production-source-revision-contract).

When this command is run from a Flatpak-hosted editor terminal, the script automatically delegates the desktop build to the host OS with `flatpak-spawn --host`. That keeps the command the same while letting Tauri and `linuxdeploy` see the real host WebKitGTK/GTK libraries needed for `.deb`, `.rpm`, and AppImage bundling. You do not need to source `tauri-env.sh` before `npm run desktop`; if it has already been sourced, the desktop wrapper removes the Flatpak pkg-config variables before running the host build.

This runs the full pipeline:

1. TypeScript compilation
2. Vite frontend build
3. Pagefind indexes all HTML documents in `public/documents/`
4. Tauri compiles the Rust backend and bundles the desktop application

The built binary is output to `src-tauri/target/release/app` (`app.exe` on Windows). Installers are generated in `src-tauri/target/release/bundle/`:

- **Linux:** `.deb`, `.rpm`, and `.AppImage`
- **Windows:** `.msi` (WiX) under `bundle/msi/` and `.exe` (NSIS) under `bundle/nsis/` when building on Windows
- **macOS:** `.dmg` (and `.app`) under `bundle/dmg/` and `bundle/macos/` when building on macOS

On Windows x64, the desktop build and dev helpers set `ORT_LIB_LOCATION` to
Sherpa's shared runtime directory under `src-tauri/target/sherpa-onnx-prebuilt/`,
preserving an explicit environment override. This prevents `ort-sys` from
fetching a second ONNX Runtime from its old `parcel.pyke.io` URL. Sherpa's build
script stages its DLLs beside `app.exe`; verify each installed MSI/NSIS build
contains `onnxruntime.dll` and `sherpa-onnx-c-api.dll` beside the executable and
can play a voice preview, including Arabic text preprocessing, on a clean
Windows machine. A successful compile alone does not verify installer contents.

`npm run desktop` uses shared native TTS and includes Hy-MT3 7B for Spanish and French document translation. The standard Linux and Windows x64 builds can use Vulkan and fall back to CPU when no supported GPU is available. Windows packages include the Vulkan loader. `npm run desktop:cuda` builds the separate CUDA package on Linux or Windows x64. The build copies the sherpa-onnx shared libraries into the Tauri resource directory and adds an rpath to `/usr/lib/Papercut/native` so installed `.deb` and `.rpm` builds can find those libraries at launch. For AppImage builds, linuxdeploy collects the shared libraries in `usr/lib` and updates the executable’s search path. The AppImage also bundles the GStreamer media framework used by WebKitGTK for audiobook playback. Native translation builds require CMake, Clang, and libclang. If you specifically need a fully static native TTS build, use `npm run desktop:static`; that path can require substantially more RAM and may be killed by the OS on memory-constrained machines.

Keep `icons/icon.png` (512px) first in `bundle.icon` in `src-tauri/tauri.conf.json`:
Tauri selects the first PNG as the default Linux window icon. Smaller sizes
remain listed for packaging. After changing icons, rebuild and relaunch the
AppImage, then check KDE's Alt+Tab switcher at the intended display scaling.

Install the generated Debian package with a dependency-aware command so WebKitGTK and GTK are installed if needed:

```bash
sudo apt install ./src-tauri/target/release/bundle/deb/Papercut_1.9.0_amd64.deb
```

If you previously used `sudo dpkg -i ...` and the app did not launch, run `sudo apt -f install` once to finish installing missing dependencies, then reinstall the newly generated `.deb`.

**macOS Gatekeeper:** Official release `.dmg` artifacts are built per-architecture and the release workflow signs, notarizes, and verifies them through the protected `apple-release` GitHub Environment. For a trusted unsigned CI or local build on macOS 15 or later, try opening the app once. If Gatekeeper blocks it, go to **System Settings → Privacy & Security** and choose **Open Anyway** if available. Release artifact names are `Papercut_<version>_aarch64.dmg` for Apple Silicon and `Papercut_<version>_x64.dmg` for Intel. Pick the one matching your Mac. Native sherpa-onnx TTS dylibs are bundled inside the `.app` resources and resolved via an `@loader_path/../Resources` rpath, so no separate runtime library install is needed.

**AppImage troubleshooting:** `npm run desktop` sets `NO_STRIP=1` because the `linuxdeploy` tool used to bundle the AppImage can fail when its bundled `strip` cannot handle the host ELF format. If AppImage packaging reports `Could not find dependency: libwebkit2gtk-4.1.so.0`, the build is running in an environment that cannot see host WebKitGTK libraries. If the build succeeds but `npm run verify:appimage-media` reports missing files, install the GStreamer base and good plugin packages above and rebuild. The desktop build wrapper handles Flatpak editor terminals by re-running the build on the host; outside Flatpak, install the Linux system dependencies above and rerun `npm run desktop`. Tauri's AppImage media bundling is fully supported on Ubuntu build systems, and Papercut builds and verifies its Linux release artifacts on Ubuntu 24.04 CI.

### Version bump checklist

For an app release, keep the frontend package version, Tauri bundle version, and Rust crate version in sync.

Update these files:

- `package.json` — React/frontend package version.
- `package-lock.json` — npm lockfile version metadata.
- `src-tauri/tauri.conf.json` — Tauri app/bundle version used by installers.
- `src-tauri/Cargo.toml` — Rust crate version.
- `src-tauri/Cargo.lock` — refreshed if Cargo records the local crate version change.
- `src-tauri/gen/apple/project.yml` and `src-tauri/gen/apple/app_iOS/Info.plist` — committed iOS project marketing/build versions.

Suggested flow:

```bash
VERSION=1.0.1
npm version "$VERSION" --no-git-tag-version
```

Then set `version` to the same value in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, and run:

```bash
cargo check --manifest-path src-tauri/Cargo.toml --features native-tts-shared
npm run build
```

Commit the changed version files together with the release changes.
Create or update `RELEASE_NOTES/vX.Y.Z.md`, and prefer a new patch tag instead of replacing a published tag if release validation finds an installer/runtime packaging issue.

**Temporary Linux release review for [RUSTSEC-2026-0724](https://github.com/RustSec/advisory-db/blob/main/crates/zbus/RUSTSEC-2026-0724.md).**
The audit exception expires at **00:00 UTC on January 10, 2027**. The locked
`tauri-plugin-opener` 2.5.3 and `tauri-plugin-single-instance` 2.4.3 pull in
`zbus` 5.17.0 on Linux. A local peer allowed to send D-Bus messages can disrupt
the connection, including forwarding documents and focusing an existing window.
The waiver leaves this risk in the shipped application.

Before tagging, a maintainer must review the risk for that release, test a
second launch with a document on Linux and check window activation. If they
accept the remaining risk, record the actual tag and their GitHub handle on a
separate line in the tagged release notes using this format:

```html
<!-- RUSTSEC-2026-0724 vX.Y.Z Linux risk accepted by @REVIEWER -->
```

Confirm the named maintainer's approval in the release PR. Automation checks
the record, not the reviewer's identity. Run
`python3 scripts/checks/check_zbus_waiver.py --release vX.Y.Z` (Python 3.11+).
All published bundles include Linux, so missing review, expiry or changes to
the reviewed lockfile entries stop the release workflow before builds.
Artifact-only candidates remain available.

Track the [5.x backport](https://github.com/z-galaxy/zbus/issues/2264) and
[Tauri migration](https://github.com/tauri-apps/plugins-workspace/issues/3716).
When both plugins resolve to patched versions of zbus (currently 6.9.0 or
later), remove this advisory's ignore, guard, tests and release requirement.
Re-run the audit with the other existing exceptions and verify Linux second
launch, file forwarding and window focus before shipping.

After publishing an app release, update the pinned version in
`site/source/release.mjs`. Verify its filenames against the assets on that
specific GitHub tag. Voice models also have releases in this repository.
If a package name changes, edit its entry in the same file. Run
`node site/build.mjs` and commit the release data and regenerated locale pages.
Merge the site update and verify the Netlify deployment and live download links;
publishing an app release alone does not update the website's pinned links.

### Running the AppImage (Arch-based systems)

On Arch-based systems, the AppImage may show a blank screen due to a WebKit GBM buffer allocation failure with modern Mesa drivers. Set `WEBKIT_DISABLE_COMPOSITING_MODE=1` to disable GPU compositing:

```bash
WEBKIT_DISABLE_COMPOSITING_MODE=1 ./Papercut_1.9.0_amd64.AppImage
```

To avoid setting this every time, export it permanently in your shell:

```fish
set -Ux WEBKIT_DISABLE_COMPOSITING_MODE 1
```

### Android APK build

The generated Android project is committed under `src-tauri/gen/android`. Build the APK with the wrapper, which prepares or uses the local JDK and sets `JAVA_HOME` automatically:

```bash
npm run android:apk
```

Use `npm run android:apk:native-tts` when building the Android APK with native audiobook generation and background playback. Native playback uses Android Media3/ExoPlayer through the official, exactly pinned `tauri-plugin-native-audio` 1.0.5 packages; API 26 is the minimum supported Android version.

Native TTS debug and release APKs both use the r30 source-built arm64 runtime.
Prepare it once on Linux x86-64 with CMake and the pinned Android SDK/NDK:

```bash
node scripts/fdroid/build-android-source-libs.js
npm run android:apk:native-tts
```

On macOS or Windows, copy the complete Linux-built `source-arm64` directory
(both `.so` files and `source-receipt.json`) to `.cache/android-production/`,
or point `SHERPA_ONNX_LIB_DIR` at that directory. Install r30 on the build host
too, for compiling the app. The wrappers reject old receipts and changed
libraries. The ordinary `android:apk` debug build needs no Sherpa preparation.

Audiobooks are not pre-rendered into the APK. Users save full audiobooks on demand from the document UI, and generated audio is stored as local app user data.

The APK is output to:

```
src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

The `--debug` flag signs the APK automatically with a development keystore.
Android requires a signed APK for installation.

For a fresh production build on Linux x86-64, follow the
[Android packaging guide](docs/android-production-packaging.md#3-build-verify-and-update)
to install the pinned tools, then run `bash scripts/fdroid/build-android-release.sh`.
It prepares the source-built inputs and builds an unsigned arm64 APK for
Android API 26+ with native TTS and search. Once the inputs are prepared,
`npm run android:apk:release` rebuilds the APK. The guide covers production
signing, verification, source and license evidence, and F-Droid submission.

If you installed a website APK older than v1.10.2, the signing key changed. Before uninstalling, [export or transfer your library](docs/library-transfer.md) off the device, including any audiobooks you want to keep. Bookmarks and reading preferences cannot be restored. Install the new APK and import the library or transfer it back.

To sideload on an Android device, enable **Install unknown apps** in Settings and transfer the `.apk` file directly (via USB, ADB, or file share).

### iOS IPA build

iOS builds use the App Store display name `Papercut Offline` and Bundle ID `io.papercut.app` from `src-tauri/tauri.ios.conf.json`. They require macOS with full Xcode, but they do not require owning a MacBook. Use a GitHub-hosted `macos-26` runner or MacInCloud for the Apple project initialization and release build. App Store uploads require Xcode with the iOS 26 SDK or newer.

`src-tauri/gen/apple` contains the generated Tauri Apple project and should stay committed. Without a MacBook, regenerate it from MacInCloud or by temporarily restoring a macOS GitHub Actions bootstrap workflow, then replace `src-tauri/gen/apple`. The equivalent macOS command is:

```bash
npm ci
npm run ios:init
```

PR CI runs unsigned iOS simulator and device builds on `macos-26` to check compilation and linking without Apple secrets. Both checks and the signed release build include offline translation. After `src-tauri/gen/apple` is committed and Apple signing/provisioning secrets exist in the protected `apple-release` GitHub Environment, the release workflow builds, verifies, uploads the iOS IPA artifact for CI inspection, and submits it to App Store Connect/TestFlight. To build the IPA manually on macOS:

```bash
npm run ios:ipa
npm run ios:ipa:native-tts
```

The iOS native TTS build uses the official sherpa-onnx iOS static XCFramework archive, verifies its SHA-256, prepares thin Cargo link archives under `src-tauri/tts/runtime/sherpa-onnx-ios/cargo-libs/`, and builds the App Store Connect IPA with `native-tts-ios`. Device builds link the thin sherpa `ios-arm64` archive directly and thin the framework-wrapped ONNX Runtime archive; simulator CI thins both upstream universal archives to arm64 before Rust sees them. The iOS feature also enables Libtashkeel through static ONNX Runtime linking by pointing `ORT_LIB_LOCATION` at the prepared iOS archive directory. Native background playback uses `tauri-plugin-native-audio` on iOS, and the generated Apple target declares Background Modes > Audio.

### Desktop build troubleshooting

The npm lockfile pins Tauri CLI 2.12.4. Older CLI 2.11 builds inject the deprecated
`STATIC_VCRUNTIME` environment variable even on Linux; use `npm ci` after pulling
the CLI update. Windows MSVC static runtime linking retains Tauri's default
`build.windows.staticVCRuntime: true`. Do not set `STATIC_VCRUNTIME=false` to hide
the warning: that still warns and changes the Windows linking policy. An
explicit legacy variable in your build environment must also be removed or
migrated to the supported configuration.

### Android build troubleshooting

If Cargo prints `Blocking waiting for file lock on artifact directory`, another Rust/Tauri build is holding the target directory lock. Wait for the other build to finish, or stop the older terminal process and rerun the command. If no Cargo/Rust process is running, rerunning with a fresh terminal normally clears it.

### Offline native multilingual text-to-speech

Papercut uses native offline TTS for saved audiobooks. Kokoro, Piper, and
Supertonic run through sherpa-onnx on desktop, arm64 Android, and iOS. SILMA
Arabic TTS is available on Linux x64 desktop as an optional Python sidecar
runtime pack that downloads only when selected. Browser preview can display the
UI but cannot synthesize audio. iOS uses the official sherpa-onnx static
XCFramework archive rather than desktop dylib bundling.

Supported catalog models:

- **Kokoro English v1.0**: existing default, 27 voices, 349,418,188-byte archive.
- **Kokoro Mandarin v1.0**: 8 voices sharing the installed English Kokoro archive, so selecting Mandarin does not download a second model.
- **Additional Kokoro languages**: Spanish, French, Hindi, Italian, and Brazilian Portuguese also share the same archive. English and Arabic remain Papercut's quality-validated languages; these additional Kokoro languages need broader native-speaker testing.
- **Supertonic 3 English and Arabic**: compact experimental voices sharing one 123 MB multilingual archive.
- **Piper Kareem Medium (`ar-JO`)**: Arabic option using sherpa VITS, one voice, 67,177,830-byte archive. SHA-256: `9ebbcea30e0fbd588f7b2cb45ee897d6aeb1bf5791cbc037a7b5a3f641e3dbce`.
- **SILMA Arabic TTS**: Linux x64 desktop-only Arabic option using a
  downloadable sidecar runtime pack and separate on-demand model files.

Models are not packaged in installers, APKs, or IPAs. The selected model is
downloaded on demand, verified before extraction, and stored in Tauri app data.
Desktop, Android, and iOS share sherpa model archives; only native sherpa
libraries differ by platform. SILMA's large Python runtime also stays out of the
ordinary installer and is installed as an optional Linux x64 runtime pack.

Arabic-dominant documents automatically suggest Piper Kareem. Users can override the model selector. Arabic sentence and clause punctuation is recognized during chunking, and every synthesis request has a hard character bound to reduce native crashes on long unpunctuated text. Piper is practical and much smaller, but it should not be described as Kokoro-equivalent quality; voice naturalness must be evaluated on target Arabic material and devices. The upstream model repository is MIT-licensed, while its dataset provenance/license is not clearly stated, so redistribution should receive a license review. On-demand download reduces app distribution risk but does not replace that review.

Arabic pronunciation remains a separate concern from HTML extraction. Piper uses eSpeak-ng phonemization, so undiacritized Arabic can still produce ambiguous or poor vowels. Native shared builds and iOS native builds include an optional Libtashkeel 1.5.0 preprocessing pipeline. Piper defaults to `libtashkeel-1.5.0`; users can select `none` to synthesize the original text. The 4,788,213-byte bundled diacritization model runs through the same ONNX Runtime used by sherpa-onnx: shared library loading on desktop/Android, and static archive linking on iOS. Source chunks and DOM spans are never rewritten: only the synthesis copy is diacritized, so highlighting remains aligned to the original document. Libtashkeel improves contextual vowel restoration but is not an Arabic language oracle; names, case endings, dialect, and ambiguous prose still require listening tests.

The HTML narration adapter now preserves prose placed directly inside readable wrappers such as legacy table cells, even when those wrappers also contain nested headings or paragraphs. A generic Arabic HTML fixture covers this pattern: its first paragraph is a direct `td` text node, while the next paragraph is inside `p`. The former extractor omitted the direct text before Piper received any chunk. Bracketed inline footnote reference links such as `[1]` and `[2*]` are skipped during narration extraction and DOM highlight indexing, while the actual footnote paragraphs remain readable later in the document. Native synthesis also expands standalone four-digit historical years on the synthesis copy only, so `1984` is spoken as "nineteen eighty four" without rewriting source chunks or highlight spans.

Compatibility is preserved: `native-save-v4-segmented` is unchanged, Kokoro keeps its exact model ID and cache key, and old preferences, manifests, records, and bundles without preprocessing metadata default to `none`. Imported audiobook bundles use stored chunk metadata for playback/status instead of re-chunking restored source, so older completed WAV audiobooks remain playable. Version-2 portable bundles retain sanitized HTML compatibility; version 3 adds a typed canonical PDF source and rebuilds derived PDF page text, search rows, metadata, and thumbnails through the existing PDF.js import path. New HTML/EPUB bundle exports retain optional source spans for each chunk, while PDFs use page/text-item locators. Older HTML bundles still rebuild highlight spans lazily from restored HTML and can use a cached exact-first, Arabic-aware live-reader text fallback. A diacritized Piper generation receives a separate audiobook ID, so it cannot silently reuse older undiacritized WAV chunks. Most books produce identical chunks. A book affected by the wrapper-text omission must be regenerated to include the newly retained prose; its corrected source signature and chunk sequence intentionally do not match the incomplete generation.

See [docs/kokoro-tts.md](docs/kokoro-tts.md) for architecture, model metadata, mobile constraints, and maintenance rules.

A disposable frontend removal rehearsal passes compilation, 61 baseline tests and
a bundle check without feature-owned runtime modules. Packaged listening,
assistive-technology/device acceptance and end-to-end timing remain pending.

The proposed **Play from here** feature is documented in
[docs/play-anywhere.md](docs/play-anywhere.md), including staged implementation,
UX, integration/removal boundaries, and acceptance criteria. Its HTML/PDF chunk lookup and
optional HTML/PDF/OCR viewport capabilities now feed verified prepared-chunk
lookup, including legacy recovery. Guarded player integration, viewport controls and independent follow/browse
behavior are implemented. The audio menu also offers **Play from selection**,
starting the selected passage’s saved segment. Device/accessibility/performance
acceptance remains pending.

Narration chunks and generated WAV files remain native app user data. Desktop uses bounded chunk playback; Android and iOS prepare a reusable local `playback.wav` for background and lock-screen playback. Build helpers continue to orchestrate npm, Cargo, Tauri, mobile SDK tooling, checked downloads, and platform library staging; they do not replace those package managers.

The audio UI supports model, voice, and optional text-processing selection, saved-only playback, resumable generation, background controls, chunk navigation with chunk and approximate word highlighting, thread tuning, opt-in diagnostics, audiobook bundle import, bundle or WAV export, delete, and saved-audio filtering.

### Browser build and preview

Build the frontend, generate the Pagefind index, then run the browser preview server with one command:

```bash
npm run browser
```

For CI or packaging steps that only need the built frontend artifacts, run:

```bash
npm run build
```

The `build` command is split into named stages for troubleshooting and CI reuse:

```bash
npm run build:typecheck
npm run build:vite
npm run build:search-index
```

</details>

## Adding Documents

Papercut now has two document paths:

- **Bundled documents** live in `public/documents/` and are indexed by Pagefind during the production build. This is still the best path for documents you ship to every user.
- **User uploads** are imported from the app UI and indexed incrementally into a local SQLite FTS database. This is the scalable path for documents users add themselves, because it does not require a rebuild or a packaged Pagefind index update.

The upload/indexing architecture is documented in [docs/user-document-search.md](docs/user-document-search.md). EPUB and PDF implementation details are tracked in [docs/epub-implementation-plan.md](docs/epub-implementation-plan.md) and [docs/pdf-ocr-scanning.md](docs/pdf-ocr-scanning.md). Local transfer architecture is documented in [docs/library-transfer.md](docs/library-transfer.md), and UI localization is tracked in [docs/internationalization.md](docs/internationalization.md). Offline translation is documented in [docs/offline-translation.md](docs/offline-translation.md).

<details>
<summary><strong>Document formats and search behavior</strong></summary>

### Bundled HTML Documents

Place your HTML files in `public/documents/`. Each document should have a standard HTML structure:

```html
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <title>Your Document Title</title>
</head>
<body>
  <h1>Your Document Title</h1>
  <p>Your content here.</p>
</body>
</html>
```

Pagefind will automatically extract and index the text content on the next build. The `<title>` tag is used as the document title in search results.

### User-Uploaded Documents

From the document list, open **Import** and choose **Files** to select one or more local `.html`, `.htm`, `.epub`, `.pdf`, `.txt`, `.md`, or `.markdown` documents. On desktop, the same supported files can be dropped onto the open Library. Installed desktop, Android, and iOS builds register as viewers for those formats, so opening a supported file with Papercut launches or focuses the app and imports it. Android registers only the file-opening action, not Share-sheet actions. Exported `.papercut-audiobook` bundles are registered the same way: opening one from a file manager imports it through the Audiobooks flow — with its notices and post-import steps — instead of the document Library, and extensionless mobile provider URLs are identified by their bundle signature. Every entry point uses the same validation, progress, duplicate handling, and partial-failure results as the picker. Choose **Paste Text** to create a searchable local plain-text document without clipboard permissions or an intermediary file. Desktop builds also offer **Folder**, which recursively imports supported files through five visible folder levels while preserving that hierarchy in the Library. HTML and EPUB produce sanitized reading HTML; plain text is escaped and reflowed into paragraphs; CommonMark Markdown is rendered and then sanitized. PDF retains a canonical source while PDF.js incrementally derives page text, search rows, page locators, and a best-effort gallery thumbnail. TXT files must be UTF-8 or explicitly BOM-marked UTF-16; Papercut does not guess ambiguous legacy text encodings. Markdown keeps readable structure but intentionally omits remote or sibling-file images, raw active content, syntax highlighting, and format-specific extensions. Uploaded documents appear under **User Uploads**, open in the format-appropriate reader, participate in the same SQLite FTS5 search UI, and can use the same TTS playback/save flow when native TTS is available. Reflowable reader appearance controls do not alter stored documents or audiobook metadata; PDF pages retain their authored appearance while app chrome follows the selected theme. Uploaded documents can also be deleted from the document list; delete removes the SQLite rows and stored source directory to free local storage.

Open **Contents** beside **Find** to browse chapters and sections. HTML and Markdown uploads show Contents when they have at least two nonempty headings outside navigation regions. Existing uploads pick up the list when you reopen them. EPUBs use the publisher’s table of contents when available. Expand a section to see its subsections, then select a passage to jump to it.

Imported audiobooks use the publisher’s Contents when the bundle includes it. Otherwise, Papercut builds the list from the same heading rules as HTML, including for older imports. Reopen an existing audiobook to see the list. Selecting a passage browses the text without seeking the audio. PDF audiobooks use the PDF’s own bookmarks.

EPUB import validates the archive container, follows the OPF spine, stores a sanitized generated reading HTML copy, and outputs normalized sections before indexing. PDF uses the same document/search store with page-aware locators and a dedicated virtualized PDF.js viewer. Image-only and hybrid PDF pages can be recognized on demand in English or Arabic with a bundled Tesseract worker; recognition is resumable, preserves the canonical PDF, and feeds the same Find, search, selection, and TTS paths as embedded text. Supported Android and iOS devices can scan multi-page documents or import existing photos into this PDF pipeline; both mobile paths have passed physical-device acceptance. Desktop camera capture is not included. Current validation and remaining platform work are tracked in [docs/pdf-ocr-scanning.md](docs/pdf-ocr-scanning.md).

### Search Behavior

Search is **explicit**: the app only searches when the user clicks the **Search** button next to the input or presses **Enter**. Typing does not trigger search. This keeps CPU and memory flat at scale (thousands of documents, large per-result fragment fetches). Bundled starter-document queries go through Pagefind, uploaded-document queries go through SQLite FTS5, and the React UI presents **Your Library** before **Starter Documents**.

- Queries are lowercased before being passed to the search providers, making search case-insensitive regardless of how the user types it (`The quick brown fox jumped over the lazy dog` and `the quick brown fox jumped over the lazy dog` return the same results).
- **Filter By Document** can include only checked documents or exclude checked documents. The resolved allowed URLs are applied inside both provider flows before result limits, rather than searching everything and hiding unrelated cards afterward.
- Every unquoted word is required. Same-section matches rank first; an uploaded document can still match when all words occur in different indexed sections, and the result card labels that broader document-level match. If any required word is absent, the document is not returned.
- Wrapping a phrase in double quotes (`"the quick brown fox jumped over the lazy dog"`) adds an **exact phrase** requirement. Mixed input remains a hybrid query: `anne "green gables"` requires both the word `anne` and the exact phrase `green gables`, and the result summary displays those clauses separately. An unmatched quotation mark is rejected beside the search field instead of silently broadening the query.
- Literal phrase checks, in-document Find, and result-target highlighting treat straight/curly quotes and the hyphen, en-dash, and em-dash family as equivalent punctuation while preserving the document's authored text and highlight offsets.
- Pagefind and SQLite FTS are still used first to find likely phrase candidates. For uploaded documents, Rust verifies phrases against indexed SQLite sections, then returns the complete occurrence count, first literal-phrase locator, and a bounded highlighted excerpt for each visible result. The WebView does not reopen uploaded HTML, EPUB, text, Markdown, or PDF sources for exact-search verification. Bundled starter documents are still verified against their source in React, with those source reads cached per URL for the session. Pagefind `content` and SQLite broad matching-section counts are not treated as exact phrase counts.
- Clearing the input clears the results panel immediately, without triggering a search.
- In-flight stale results are dropped: if the user fires a new search before the previous one resolves, the earlier result set is discarded and never rendered. Re-submitting the identical active query is a no-op instead of starting duplicate provider work.
- Search status reports the number of indexed documents in the active scope and follows real pipeline phases. Uploaded SQLite searches stream candidate discovery, literal-phrase verification, and result/evidence construction through a channel scoped to that invocation; the frontend then reports ranked-result loading and excerpt preparation when those steps occur. Fast phases may finish before the browser paints them, while a local-processing reassurance appears after five seconds. Provider failures remain separate from an empty result set, and the UI does not invent completion percentages for work the providers cannot measure.
- SQLite indexes uploaded sections by document and reading order, so exact verification and source-linked navigation do not rescan and resort the complete section table for each result. Debug builds emit one privacy-safe `[search] native performance summary` with database-open, candidate, verification, exact-evidence, result/evidence, per-term aggregation, and total timings; query text and document titles are not logged.
- Uploaded-document snippets are produced by SQLite FTS and sanitized again before rendering in React. SQLite groups sections before applying the document limit, returns the best matching snippet per uploaded document, and computes complete matching-document/section counts before limiting the visible cards. Broad two-to-six-term results show compact per-term section coverage directly on each card instead of requiring a separate comparison mode. A single **Explore matches** disclosure contains up to two additional ranked passages, a twelve-bin supporting-section distribution, and term-specific occurrence controls. Counts for cross-section results are explicitly described as sections containing at least one query word; same-section results retain matching-section wording. Every passage/bin opens its supporting section or PDF page and highlights the first literal marked token when one is available. Cross-section mixed queries target the first verified exact-phrase section instead of the best unrelated broad-term section; exact results do not present broad candidate bins as phrase evidence. HTML, EPUB, TXT, and Markdown use persisted section ordinals and safe reader markers, while PDFs keep page-aware targets.
- From **Explore matches**, users can request an on-demand concordance for any available required phrase or term. Native SQLite work returns the complete literal occurrence count and 50 highlighted context lines at a time without loading document source into the WebView. Each line opens its indexed section or PDF page and highlights that specific occurrence, including repeated matches inside the same section. Exact results with only one occurrence omit the redundant explorer because the primary result already opens that match.
- The "No documents found" message only appears after a search has actually been submitted (via Search button or Enter), not while the user is still typing.

</details>

## Flatpak Environment

<details>
<summary><strong>Flatpak development setup</strong></summary>

If running VS Code or Codium from a Flatpak, source the environment helper before running development Tauri commands:

```bash
source ./tauri-env.sh
npm run tauri:dev
```

This sets `PKG_CONFIG_PATH` and `PKG_CONFIG_SYSROOT_DIR` to point at the host system libraries mounted at `/run/host/`. Production desktop builds use `npm run desktop`, which delegates to the host automatically when Flatpak is detected so AppImage bundling can resolve host WebKitGTK dependencies.

</details>

## Project Structure

<details>
<summary><strong>Repository layout</strong></summary>

```
papercut.io/
├── public/documents/              # Bundled HTML documents indexed by Pagefind
├── src/                           # React frontend
│   ├── assets/                    # Bundled UI assets, including the header icon
│   ├── components/                # Reusable UI and reader/search/library panels
│   ├── hooks/                     # Shared React state hooks
│   ├── i18n/                      # App locale provider and translation catalogs
│   ├── library-transfer/          # Local transfer UI and native API adapter
│   ├── pdf/                       # PDF import/extraction client helpers
│   ├── tts/                       # Audiobook API, components, hooks, storage, diagnostics
│   ├── uploads/                   # User-upload client API and types
│   ├── utils/                     # Search, formatting, document, and debug helpers
│   ├── viewers/                   # Document viewer registry and viewer implementations
│   ├── App.tsx                    # App shell and tab orchestration
│   ├── App.css                    # Main app styles
│   ├── index.css                  # Base styles
│   └── main.tsx                   # Entry point
├── src-tauri/                     # Tauri / Rust backend
│   ├── src/document_uploads/      # Runtime document import + SQLite FTS indexing
│   ├── src/library_transfer/      # Portable and nearby-device library transfer
│   ├── src/native_tts/            # Native sherpa-onnx TTS and audiobook bundles
│   ├── tts/model-manifest.json    # Pinned native TTS model catalog
│   ├── tauri.conf.json            # Base Tauri config
│   ├── tauri.ios.conf.json        # iOS Bundle ID / App Store config
│   └── tauri.linux.conf.json      # Linux shared-library bundle config
├── scripts/                       # Commands grouped by purpose; see scripts/README.md
│   └── lib/                       # Shared and platform-specific script helpers
├── site/                          # Generated multilingual static website
├── docs/                          # Feature and architecture notes
├── index.html                     # HTML shell
├── vite.config.ts                 # Vite configuration
├── package.json                   # Scripts and dependencies
└── tauri-env.sh                   # Flatpak development environment helper
```

</details>

## License

Papercut is available under the [MIT License](LICENSE.md). Licenses and source
details for bundled third-party software are listed in
[Third-Party Notices](THIRD_PARTY_NOTICES.md).

## AI Audio Use Notice

Papercut's guidance for generated audio is available in the
[AI Audio Use Notice](AI_AUDIO_USE_NOTICE.md).

[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io.svg?type=small)](https://app.fossa.com/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io?ref=badge_small)

[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io.svg?type=large&issueType=license)](https://app.fossa.com/projects/git%2Bgithub.com%2Fmuhannadnouri%2Fpapercut.io?ref=badge_large&issueType=license)
