# Android production packaging and F-Droid

Updated 2026-11-04 on task/android-production-packaging. Production packaging is
implemented and locally checked; the F-Droid publication gates remain below.
No production release or F-Droid submission has been made.

**Sherpa Stage 3b update (November 12, 2026, working tree under review):**
Native TTS now builds Sherpa 2.0.1 (`af2d8d81dbfa61c4cea4c568da78f3982edca005`)
and Piper phonemize 1.5.9 (`dae4d2d831f9f0817355f7c0e8abd98c2fb0a49d`)
from unchanged source through `scripts/lib/android/source.js`; the F-Droid
entrypoint delegates to that same recipe. NDK 30.0.16248370/API 26 and Maven ORT
1.27.0 are retained. Both arm64-v8a and x86_64 outputs have source/tool/ABI/hash
receipts. Only `libsherpa-onnx-c-api.so` and `libpiper_phonemize_core.so` are staged;
Gradle supplies `libonnxruntime.so`. There is no new Android prebuilt fallback.
Explicit stale/missing source inputs fail closed. Default developer/emulator
preparation builds the same recipe on cache miss.

Notices now include utf8proc and the external Piper/eSpeak provenance. The
corresponding-source tool packages the pinned Piper source archive and its pinned
eSpeak/ucd dependency archive; neither source is locally patched. The inventory
records current native pins separately from historical evidence below. Prior
APK hashes, reproducibility matches, scanner results and publication checks are
**historical**, not proof for this runtime. Repeat required package/F-Droid and
reproducibility gates before publication; this pass publishes nothing. See the
[Stage 3b handoff](sherpa-onnx-upgrade.md#stage-3b-handoff--november-12-2026).

For command discovery, start with the [script command map](../scripts/README.md).
Android entry scripts are in scripts/android/; the native source recipe and
optional OCR/PDF probes are in scripts/fdroid/. Tests sit in adjacent __tests__/
folders. Public npm command names, shipping features and isolated signing remain
stable; CI selection includes the shared build inputs described below.
Source-build caches are excluded from ordinary Vitest test discovery. The
owner-approved Maven ORT route, source inventory and reproducibility work are
documented below.

## Agreed scope

- Shared Papercut signature across GitHub and F-Droid; prove reproducibility first.
- Retain io.papercut.desktop, arm64/API 26+, TTS, Arabic preprocessing, conceptual
  search, OCR, scanning and the existing reading/library features.
- The owner creates and backs up the production key. Existing debug installations
  are test-only and may be reset/reinstalled.
- Device acceptance uses Google Pixels, including Pixel 6.
- Draft English/Arabic listings with GitHub Issues support. Texts and the existing
  icon are under fastlane/metadata/android/; screenshots await device testing.
- GPL notices/source inventory are prepared for review. Papercut's root MIT license
  declaration has not been changed or approved for replacement.
- Repository-owned packaging scripts and tests use JavaScript.

Byte-for-byte matching against the developer's APK is required for the agreed
shared-signature route, rather than for every F-Droid inclusion. F-Droid can
otherwise build and sign an app with its own key; that creates a separate update
identity. Independent matching connects the released APK to the declared source
and build inputs. It does not replace source/security review, licensing checks
or device tests. See F-Droid's [submission guide](https://f-droid.org/en/docs/Submitting_to_F-Droid_Quick_Start_Guide/#setup-reproducible-build).

## 1. What changed, and what remains

| Area | This pass | Remaining gate |
| --- | --- | --- |
| Production command | npm run android:apk:release keeps the shipping TTS/search features and omits debug mode; real unsigned APK checked | Pixel acceptance |
| Signing | Build/check unsigned APK first; sign with SDK apksigner on a fresh runner in the protected android-release environment | Owner creates key and GitHub secrets; validate the actual production certificate |
| Versioning | Committed Android code 1010000 matches the inspected 1.10.0 debug test APK | Choose the first new production version/tag with the owner; test increasing-code updates |
| Native staging | Native TTS debug and release use source-built r30 Sherpa; receipt and link-input hashes checked; stale archive ABI copies removed; ORT comes from the pinned Maven AAR | Independent CI/buildserver proof and device inference |
| APK checks | JS verifier checks identity/version, non-debuggable manifest, certificate, arm64 contents, required libraries, license presence and 16 KB ELF/ZIP alignment; disposable-key signing passes | Production certificate and clean-build reproduction |
| Source recipes | Pinned JS recipes build the Sherpa library against the pinned Maven ORT AAR, three OCR cores and four PDF codecs with a matching PDF.js worker; local compatibility checks pass | Integrate approved source outputs, freeze the complete environment and prove clean APK reproduction |
| F-Droid | Licensing decisions recorded, notices ship in the APK, and corresponding-source tooling and metadata draft are in place. Local source and APK scans pass with the pinned r30 toolchain | Clean buildserver and build-input review, production certificate and signature proof, and submission review |

Ordinary Android CI builds and verifies one unsigned production APK, runs the
transfer plugin's JVM tests, then uploads that APK. It does not assemble a debug APK.
The release workflow requires the signed production APK and expected certificate;
its download filename remains Papercut_vX.Y.Z_android-arm64-v8a.apk.

### Tauri CLI alignment (2026-11-11)

The npm lockfile now pins Tauri CLI 2.12.4, replacing 2.11.4's deprecated
`STATIC_VCRUNTIME` injection during desktop builds. Rust dependencies, Android
SDK/NDK pins, shipping features, signing, and tracked generated projects are
unchanged. The CLI is shared by desktop and mobile packaging, so earlier APK
reproducibility receipts remain evidence for their recorded inputs, not proof
for this updated CLI. Refresh release/source-build comparisons before shipping.

The production helper's explicit Android link flags were rechecked against
cargo-mobile2 0.22.5, used by CLI 2.12.4. Its `android/target.rs` still supplies
`-landroid`, `-llog`, and `-lOpenSLES`, matching the prior 0.22.4 implementation;
no remap or link-flag change is needed. Linux/Android build checks are separate
from Windows/macOS/iOS CI and installed-device acceptance.

Local validation on `task/build-warning-cleanup`: 27 shipping/build-environment/
reproducibility-helper tests, 341 native tests (5 ignored), and all 9 Android
discovery JVM tests pass. `npm run desktop` produces AppImage, DEB, and RPM;
`npm run android:apk:native-tts` produces the debug APK using the existing pinned
NDK installation. Both logs omit the deprecated runtime and unused `SERVICE`
warnings. Locale/type/frontend/search-index checks run through the build hooks.
Existing Vite size and Gradle/test deprecation warnings remain outside this
cleanup. No production APK comparison, signing, or physical-device test was run.

### CI scope and timing

The [mobile-scope baseline run](https://github.com/muhannadnouri/papercut.io/actions/runs/41739896570/job/126282579237)
at 5126597f passed shared checks, Android and iOS. Android took 20m17s: debug APK
7m26s, unsigned release APK 10m06s, plugin tests 39s and release verification 2s.
Rust's cache missed; optional emulator inference was skipped. These results do
not establish installed-app acceptance or a release-only timing improvement.

Routine CI keeps the production feature set and APK checks. The existing
testDebugUnitTest task compiles/tests the library-transfer plugin on the JVM;
its name does not imply that the app's debug APK must be built. Run it after
the release build, which generates the ignored tauri.settings.gradle and plugin
paths that Gradle needs on a fresh checkout. Local development keeps
npm run android:apk:native-tts for a debug APK. Provider inference remains an
explicit workflow_dispatch option with its existing model-artifact dependency.

Local validation: the standalone unit-test task graph contains no app/Rust build
or debug APK assembly tasks; all nine tests executed and passed with no skips.
The generated project metadata was present for that local test. Workflow checks
confirm one APK build/upload and preserve the remaining jobs, filters and optional
inference steps.

Release-only CI is now verified in two runs at 3d7692a8. Both Android jobs passed
release verification and the executed plugin unit-test task, and each run uploaded
exactly one artifact, papercut-android-release-unsigned-apk. Emulator inference
remained skipped. Durations below are approximate, measured from job log timestamps.

| Android job | Total | APK build step(s) | Plugin tests | Rust cache |
| --- | --- | --- | --- | --- |
| Baseline above, debug + release | 20m17s | 7m26s + 10m06s | 39s | Miss |
| [Release-only run 1](https://github.com/muhannadnouri/papercut.io/actions/runs/41750102273/job/126315238787) | 12m24s | 9m45s | 42s | Exact hit |
| [Release-only run 2](https://github.com/muhannadnouri/papercut.io/actions/runs/41752729236/job/126324396071) | 7m45s | 5m30s | 29s | Exact hit |

Both new runs restored the same approximately 1.25 GiB Rust cache with key
v0-rust-android-Linux-x64-ade52a28-81f06068 and reported it up to date afterward.
They also hit the same npm cache. This is not a cold/warm comparison: the second
run's improvement cannot be attributed to a cache newly saved by the first.
Other steps varied too (npm ci: 37s versus 18s); the logs do not establish the
cause. The observed job reductions of about 39% and 62% combine the workflow
change, cache state and run variability, rather than isolating one cause or
establishing a guaranteed duration. No release-only cold-cache run was forced.

Retain the single release build and current cache policy. Shared checks took
about 6m07s and 7m18s respectively before Android could start. Assess parallelizing
packaging with shared checks as a separate proposal: it trades faster feedback
for extra work on failing changes and must preserve required checks and the
optional inference-model handoff. Signing remains isolated in the release workflow.

### Deferred: parallel mobile CI

Shelved at the owner's request while F-Droid preparation resumes. The design
below is retained for later review; implementation is not approved. The owner's
agreement to require CI result applies only if that future check is implemented,
and is not a prerequisite for continuing F-Droid preparation.

Start Android/iOS packaging alongside checks after change detection. Keep the
desktop matrix and SILMA packaging behind checks for this first stage. The
measured mobile checks barrier was 6-7 minutes; overlapping it can reduce waiting,
but runner queues and resource variation prevent a guaranteed time saving.
Packaging will consume runner time even when checks subsequently fail.

| Job | Proposed prerequisites | Purpose |
| --- | --- | --- |
| checks | changes | Existing tests/audits and optional verified model upload |
| build-android, build-ios | changes | Existing selected mobile packaging checks |
| New Android/iOS inference jobs | changes, checks, matching platform build | Only explicit mobile/full provider_inference runs |
| New CI result job | changes, checks, all packaging/inference jobs | Validate expected outcomes, including skipped jobs |

Implementation sequence after approval:

1. Move the existing mobile inference steps into two optional platform jobs.
   Retain the same-run verified model artifact and existing native test harness.
   Prepare native libraries through the existing Android/iOS preparation commands
   on each fresh runner; compile the provider tests without rebuilding an APK or
   iOS app there. These are native-provider tests, not installed-app smoke tests.
2. Remove the checks dependency from the two mobile packaging jobs. Keep their
   job IDs, path/scope filters, production features and APK verification. Desktop
   and SILMA keep their current sequencing.
3. Share dependency caches between each platform's packaging/inference jobs.
   Android retains shared-key: android. Use shared-key: ios in both iOS jobs;
   replacing the current job-derived key creates a one-time cold iOS namespace.
   Keep failure caching off and leave protected release signing untouched.
4. Add an always-evaluated CI result job and a small JS checker/self-test. Change
   detection must succeed; every requested job must succeed. Reject failures,
   cancellation and unexpected skips. Accept skips only for work that was not
   selected, including documentation-only PRs and disabled inference. Existing
   checks remain visible; the result job also covers the desktop matrix/SILMA
   whenever their scopes select them.
5. Review main's required-check configuration separately. The branch endpoint
   currently reports protected: false with checks enforcement off, and the
   ruleset collection is empty. Detailed protection reads returned 403, so these
   findings need owner confirmation. The owner approved requiring CI result before merging;
   a workflow status alone does not configure merge enforcement. No repository
   setting change is authorized by this proposal.
6. Validate documentation-only, cheap, mobile and full scopes; both inference
   settings; and checker cases for failure, cancellation and unexpected skips.
   Then have the owner push and run mobile CI with inference off and on. Confirm
   parallel starts, same-run model availability, complete result reporting and
   one unsigned Android APK. Once CI result has appeared, the owner can select
   it as a required check before merging, as agreed. Compare
   timing and runner use before expanding to
   desktop/SILMA parallelism.

Proposed scope: ci.yml, one JS result checker with self-tests, and this guide.
No implementation or settings change has been made for this proposal.
[Job prerequisites](https://docs.github.com/en/actions/how-tos/write-workflows/choose-what-workflows-do/use-jobs),
[required status checks](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)

## 2. Owner: create and configure the signing key

Use your existing production key if one already signs Papercut's direct APKs.
Otherwise run this once with a JDK installed. Keep the keystore in a private
directory outside the repository, make an encrypted recovery backup separately,
and store the passwords in your password manager. This key is the signing
identity for direct APK and F-Droid updates.

~~~bash
umask 077
mkdir -p ~/.local/share/papercut-signing
chmod 700 ~/.local/share/papercut-signing
keytool -genkeypair -v -storetype JKS \
  -keystore ~/.local/share/papercut-signing/papercut-release.jks \
  -alias papercut -keyalg RSA -keysize 4096 -validity 10000
keytool -list -v \
  -keystore ~/.local/share/papercut-signing/papercut-release.jks -alias papercut
~~~

Choose the certificate details when prompted. Record the store and key passwords;
both GitHub entries below are required even if the passwords are identical.
Record the public certificate's SHA-256 fingerprint without colons.

For local-only signing, use the keystore directly with the commands in
section 3. For GitHub signing, make a temporary Base64 copy in the same
private directory.

~~~bash
umask 077
base64 -w 0 ~/.local/share/papercut-signing/papercut-release.jks \
  > ~/.local/share/papercut-signing/papercut-release.jks.base64
~~~

In GitHub repository **Settings → Environments**, create **android-release**.
Restrict it to trusted workflow refs/release tags and enable required reviewers
where available. Manual dispatch runs the selected workflow ref while checking
out the requested release tag: approve both the workflow and tag contents.

| Environment secret | Value |
| --- | --- |
| ANDROID_KEYSTORE_BASE64 | Contents of papercut-release.jks.base64 |
| ANDROID_KEY_ALIAS | papercut |
| ANDROID_KEYSTORE_PASSWORD | Keystore password |
| ANDROID_KEY_PASSWORD | Key password |

Add the environment **variable** ANDROID_SIGNING_CERT_SHA256 with the public
certificate's 64 hexadecimal SHA-256 digits. The Base64 file contains the same
private key as the keystore. Remove the Base64 copy after saving the environment
secret. Keep the keystore, backup and passwords out of chat, source control,
F-Droid metadata and build artifacts. Only the public fingerprint goes into
`AllowedAPKSigningKeys`. This environment and all five entries were configured
by the owner on 2026-11-09.

The build job uploads an unsigned input artifact. A separate protected signing
job uses a fresh runner with no npm install, compilation or restored build cache.
It verifies the input before creating the temporary keystore, supplies passwords
to apksigner through environment variables, removes the key even on failure,
then verifies the public certificate. Only the verified signed artifact matches
the publisher's artifact selection; the publisher waits for signing to succeed.
Prepare the key now, but do not publish until the license, reproducibility and
device acceptance gates below are complete.

Keep **immutable releases disabled** in repository settings. The publisher
attaches signed assets to the release after the protected signing job runs, so
a release must stay editable until publication completes. Two related rules:
deleting a release also deletes the tag it owns, and a deleted immutable
release's tag name stays permanently reserved — v1.10.1 was lost this way
before publication, which is why the first signed release is v1.10.2.
[Android signing](https://developer.android.com/studio/publish/app-signing),
[Tauri signing](https://v2.tauri.app/distribute/sign/android/)

## 3. Build, verify and update

`npm run android:apk:native-tts` is the development/debug build. It uses the
same Sherpa runtime as release. On Linux prepare it with
`node scripts/fdroid/build-android-source-libs.js`.
On macOS/Windows, copy the complete Linux-built `source-arm64` directory
including its receipt and both shared libraries, and install r30 locally for
compiling the app. Both wrappers default to `.cache/android-production/source-arm64`;
`SHERPA_ONNX_LIB_DIR` can select another prepared directory.

~~~bash
# Use a clean checkout of the commit or release tag you intend to compare.
# Linux x86-64 with Node pinned in .nvmrc, JDK 17 and Android SDK command-line tools.
export ANDROID_SDK_ROOT=/path/to/android-sdk
export ANDROID_HOME="$ANDROID_SDK_ROOT"
sdkmanager --sdk_root="$ANDROID_SDK_ROOT" \
  "platforms;android-36" "build-tools;35.0.0" "ndk;30.0.16248370"
rustup toolchain install 1.98.1 --profile minimal --target aarch64-linux-android
export RUSTUP_TOOLCHAIN=1.98.1
npm ci
node scripts/fdroid/prepare-android-wasm-tools.js
bash scripts/fdroid/build-android-release.sh
node scripts/android/verify-android-apk.js --unsigned \
  src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
~~~

The verifier uses Node, Cargo, unzip, Android SDK Build Tools 35.0.0 and
ANDROID_HOME or ANDROID_SDK_ROOT. It adds no npm dependency. Unsigned APKs are
validation inputs, not installable release downloads.

You can also use the unsigned artifact from a successful PR CI run. Extract it
to a separate QA folder, run the verifier with that APK's path from the
matching source checkout, and point `apk_dir` below at the QA folder. Keep the
QA APKs separate from the private key directory.

For local signing, finish the build and verify the unsigned APK first. Open
a fresh shell. Export `ANDROID_HOME` or `ANDROID_SDK_ROOT`, the recorded public
`ANDROID_SIGNING_CERT_SHA256` and `RUSTUP_TOOLCHAIN=1.98.1` for the
verifier. Set `ANDROID_KEYSTORE_PATH` to the absolute keystore path and
`ANDROID_KEY_ALIAS` to its alias. Read passwords interactively in a
subshell used for signing.

~~~bash
apk_dir=src-tauri/gen/android/app/build/outputs/apk/universal/release
(
  set -e
  sdk_root="${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_HOME or ANDROID_SDK_ROOT}}"
  read -rsp 'Keystore password: ' ANDROID_KEYSTORE_PASSWORD; printf '\n'
  read -rsp 'Key password: ' ANDROID_KEY_PASSWORD; printf '\n'
  export ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_PASSWORD
  "$sdk_root/build-tools/35.0.0/apksigner" sign \
    --ks "$ANDROID_KEYSTORE_PATH" --ks-key-alias "$ANDROID_KEY_ALIAS" \
    --ks-pass env:ANDROID_KEYSTORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD \
    --out "$apk_dir/app-universal-release.apk" \
    "$apk_dir/app-universal-release-unsigned.apk"
) && node scripts/android/verify-android-apk.js "$apk_dir/app-universal-release.apk"
~~~

Do not modify/realign an APK after signing. The unsigned build must pass alignment
checks first. [apksigner](https://developer.android.com/tools/apksigner)

For device acceptance, copy the verified signed APK onto the test phone and
open it there. If a debug-signed build is already installed, use a clean test
device or back up its data before removing it. Use the same signing certificate
and a greater version code for the upgrade candidate. Test that install in
place with the original candidate and its data still on the phone.

For every public update:

The next public release is **v1.10.2**. v1.10.1 was never published: its tag
name is permanently retired because this repository keeps releases immutable,
and deleting an immutable release does not free its tag name for reuse. Do not
revisit v1.10.1.

1. Synchronize npm/package lock, Cargo and Tauri versions; increase the committed
   bundle.android.versionCode in tauri.android.conf.json. Avoid per-build counters.
2. Add fastlane/metadata/android/en-US/changelogs/<versionCode>.txt and the Arabic
   counterpart. Commit before creating the stable vX.Y.Z tag; never move it.
3. Publish the verified APK as `Papercut_vX.Y.Z_android-arm64-v8a.apk` using
   the same key. Run `npm run prepare:source-archive` from the matching
   checkout after the Android build, and attach its output to the release.
   Pushing the release tag starts the full GitHub Release workflow, including
   desktop and iOS jobs. For a manual publication, upload the locally signed
   APK and source archive to the GitHub release for the exact tag. Check that
   no automated publisher is running for that tag before uploading. Use the
   local signing route without a release tag for device-only candidates.
4. F-Droid's recipe detects stable tags, rebuilds source and compares against that
   exact signed APK. A mismatch blocks publication for the shared-signature route.
   Configure UpdateCheckData for committed Tauri version/code rather than ignored
   generated tauri.properties; maintain the recipe when toolchains change.
5. Monitor F-Droid build/publication results and test the installed update.
   Publication is asynchronous; no new in-app updater is needed.

F-Droid's own signing is an alternative, but has not been selected. Independently
signed APKs cannot normally update one another. F-Droid needs the upstream signed
APK/public certificate for reproduction, not the private key.
[Reproducible builds](https://f-droid.org/en/docs/Reproducible_Builds/),
[update metadata](https://f-droid.org/en/docs/Build_Metadata_Reference/)

## 4. Why the existing packaging looked this way

[PR #2](https://github.com/muhannadnouri/papercut.io/pull/2) deliberately introduced
debug-signed sideloading.
[PR #5](https://github.com/muhannadnouri/papercut.io/pull/5) and commit
[9201947f](https://github.com/muhannadnouri/papercut.io/commit/9201947f55ee3c259e657aa2e73a672c256d6d47)
added checked Sherpa downloads/JNI staging: Rust needs an ABI-specific link
directory, while Gradle separately needs runtime libraries to package.

Commit [e532670a](https://github.com/muhannadnouri/papercut.io/commit/e532670a58590a04828a4d5c02849be381ab7bd1)
aligned platforms on Sherpa 1.13.4. Commit
[8085cf5c](https://github.com/muhannadnouri/papercut.io/commit/8085cf5c4e2d5951f127fcad9ba11a18d47b20ea)
and [PR #79](https://github.com/muhannadnouri/papercut.io/pull/79) established the
shared ORT path without a Libtashkeel fork. MemSearch records from 2026-10-07
corroborate those decisions. Native TTS replaced slow browser inference; large
voice models remained optional downloads. CameraX was chosen to support
offline/de-Googled Android, avoiding Play Services.

There is no evidence that the archive path was designed or approved for F-Droid.
The proposed change preserves the shared runtime and changes build provenance.
[TTS details](kokoro-tts.md), [scanner decisions](pdf-ocr-scanning.md)

## 5. Source and license evidence

F-Droid requires FLOSS code, compatible dependency licenses, public source, a free
toolchain, a unique ID, a maintained working app and appropriate disclosures.
Binary dependencies need acceptable source-build or permitted repository
provenance; checksums alone do not approve arbitrary GitHub binaries. Proprietary
SDKs cannot be excused by anti-feature labels. Executable downloads require
informed opt-in. Assets also need redistribution rights.
[Inclusion policy](https://f-droid.org/en/docs/Inclusion_Policy/)

| Source | Pinned revision/evidence |
| --- | --- |
| Sherpa 1.13.4 | 142807252687d81b40d6315f23470a1512a00de3 |
| ORT 1.27.0 | Maven Central AAR SHA-256 077dec5e2d821234c7dc0aba584bec8f999854b546c754cab93a90741c56fbeb; source-probe commit 8f0278c77bf44b0cc83c098c6c722b92a36ac4b5 retained in history |
| Tesseract.js core 7.0.0 | acffef2b66eb44a31df297e11d905f4b39001068 and pinned submodules |
| PDF.js 6.2.108 | 0365cbde028bd92e58f2dab1bb70cd30ac7acfd7 |
| Piper phonemization | f3ff95afc03640bc1399e113e83361192a2fafb4, MIT |
| eSpeak NG | ed530aa113046142eb5115cf2fc9157854d0ffe1, GPLv3 with later-version grants in source headers |

**Native probe:** ORT and Sherpa's C API compiled for arm64/API 26 with NDK 29.0.13846066,
TTS enabled, JNI/executables/tests/PortAudio/WebSockets/diarization disabled.
Both pass 16 KB ELF alignment. Sherpa was relinked against the source-built ORT;
its only non-system dependency is libonnxruntime.so, which needs only Android
system libraries. This is a source-built native pair, not yet an inference result
or proof that every executable dependency in the APK is built from source.

Sherpa's own Android script downloads prebuilt ORT by default. Supply external
ORT headers/libraries instead. Current ORT probe: Release/shared, full CPU operator
set, API 26, two workers, no tests/proprietary provider. Local commands, fetched
sources and logs are in ignored .cache/android-production/.
The stripped source-built Sherpa library is in source-arm64/ beneath that cache;
the recipe now links it against the Maven AAR's ORT inputs (see the provisioning
paragraph below). Its source-receipt.json records
the local output hashes; these are probe results, not approved reproducibility
reference hashes. Staging with SHERPA_ONNX_LIB_DIR pointing there and repackaging
produces an APK that passes verification; in the earlier probe both packaged
native libraries exactly matched the source-built inputs. The current output
provides the same link inputs to the Rust build, with the packaged ORT always
coming from the AAR.
That earlier probe reused the compiled app library and current WASM assets.
Android CI and the Release workflow now run the same source Sherpa recipe as
the F-Droid draft, require its output without a prebuilt fallback, and keep
the Maven artifact for ORT. Native TTS development now uses that source recipe
too; the upstream archive remains an optional emulator inference fixture.
Updated CI binary equality and device inference remain acceptance gates.
[Sherpa Android script](https://github.com/k2-fsa/sherpa-onnx/blob/v1.13.4/build-android-arm64-v8a.sh),
[ORT source builds](https://onnxruntime.ai/docs/build/android.html)

**Production ORT provisioning (approved 2026-11-03):** Gradle supplies
libonnxruntime.so from the pinned Apache-2.0 Maven artifact
`com.microsoft.onnxruntime:onnxruntime-android:1.27.0`; F-Droid permits
appropriate FLOSS artifacts from trusted Maven repositories, and this app
already ships 100+ resolved Maven dependencies. Verified against that exact
artifact: arm64 16 KB ELF alignment, embedded version string 1.27.0 identical
to the archive-bundled ORT, and libsherpa-onnx-c-api.so's only non-system
dependency being libonnxruntime.so. Sherpa staging now copies only
libsherpa-onnx-c-api.so and deletes stale libonnxruntime.so copies that would
collide with the AAR at packaging time; the AAR's unused libonnxruntime4j_jni.so
Java-binding glue is excluded. Release builds keep the arm64-only ABI filter;
debug/emulator builds merge all four AAR ABIs. The source recipe now links this
same AAR for Sherpa's build-time ORT, and staging honors
SHERPA_REQUIRE_SOURCE=1 to refuse the prebuilt archive in source-only builds.
The earlier full ORT source-build recipe remains in git history as the
investigation/fallback path.

**WASM:** Tesseract's upstream build uses Emscripten 4.0.15. The probe uses an
isolated local installation because Docker's daemon is unavailable. CMake 4
requires CMAKE_POLICY_VERSION_MINIMUM=3.5; Sherpa also uses
CMAKE_POLICY_DEFAULT_CMP0169=OLD. No upstream source fork was needed. Rebuild and
replace paired LSTM/SIMD/relaxed-SIMD WASM loaders together, then test English/Arabic
OCR. Source outputs have not silently replaced the app's npm assets.
All three shipping LSTM cores (plain, SIMD, relaxed SIMD) initialize the installed
English/Arabic data and correctly recognize upstream's English small-image OCR
fixture and a synthetic Arabic line rendered with the repository's Noto Naskh
font. That smoke test does not establish general recognition quality or Android
browser compatibility. The committed recipe builds only these three shipping
LSTM variants, omitting upstream's unused legacy variants.

### Repeatable source recipes

Run from the repository root on Linux x86-64. Android CI, release and the
F-Droid draft use the shared Sherpa, OCR, PDF and Pagefind recipes. Generated files stay in
ignored .cache/android-production/. The scripts reject a wrong source revision,
tracked edits and untracked files outside upstream ignore rules. Existing source
checkouts are never reset. Named *-work directories are disposable and replaced
on each OCR/PDF run. Do not store personal work there.

Prerequisites: npm ci for the application, Node pinned in `.nvmrc`, Git,
OpenJDK 17, CMake 4.4.5, make, patch, autoconf, automake, libtool,
pkg-config, a host C/C++ compiler and Android SDK/NDK 30.0.16248370.
Production Rust builds select the named 1.98.1 toolchain, not the floating
stable alias; install its Android target with
`rustup target add --toolchain 1.98.1 aarch64-linux-android`.
The shared provisioning script uses emsdk installer commit
`c0bb220cb6e6f4e0fabb6f6db9efd53390ef5e56` and verifies the Emscripten 4.0.15
and Node 22.16.0 archives against their published SHA-256 values before
installation, including when those archives are cached. It reinstalls the SDK
under `.cache/android-production/emsdk`, verifies the CMake archive, and
installs the locked wasm-bindgen CLI. The shared release script uses that SDK.

~~~bash
rustup toolchain install 1.98.1 --profile minimal --target aarch64-linux-android
node scripts/fdroid/prepare-android-wasm-tools.js
bash scripts/fdroid/build-android-release.sh

# Recheck already-built outputs without recompiling.
node --test scripts/fdroid/__tests__/check-source-build-selftest.js
node scripts/fdroid/__tests__/check-source-ocr.js
node scripts/fdroid/__tests__/check-source-pdf.js
~~~

The native recipe downloads the pinned Maven ORT AAR, re-verifying its
SHA-256 even on cached copies, refreshes the C/C++ headers and arm64 runtime,
builds Sherpa's C API against them, strips the Sherpa library and checks ELF
alignment, and copies the AAR runtime beside it as the Rust link input. It no
longer compiles ORT. The native staging step checks the expected Sherpa and
ORT pins as well as the library hashes. The production APK wrapper also checks
the Pagefind source pin and binary against its receipt. Source archive
hashes remain governed by the pinned upstream CMake/dependency files. The OCR
recipe uses upstream's pinned image libraries and compiler flags, with only a
two-worker limit and selection of the three LSTM targets. It does not run the
upstream dependency installer against the host OS. Generated loaders and WASM
must move together. The compiler maps the OCR work path in Tesseract's
diagnostic strings to `/build/papercut-ocr`.

PDF.js's normal build copies already-built codecs. Its separate wrapper
Dockerfiles use floating Emscripten/Rust tags; QCMS additionally runs cargo update.
Our recipe pins Emscripten, Rust, QCMS's existing Cargo.lock and wasm-bindgen CLI,
applies the pinned upstream patches, and keeps compiler caches inside the project.
The C and Rust compilers map host paths in diagnostics before producing the
WASM and JS fallbacks. The release asset step requires receipts from the
path-normalized PDF and OCR recipes. PDF staging requires the complete
receipt-listed file set, including codec license files. The PDF recipe uses PDF.js's locked npm dependencies
and upstream legacy build tasks to rebuild the API, minified worker and viewer
with the matching glue.
The PDF checkout includes enough history for Gulp to generate version 6.2.108;
a one-commit checkout silently reports 6.2.0 and is rejected. No application npm
or Cargo dependencies were upgraded.

| PDF component | Wrapper pin | Underlying input |
| --- | --- | --- |
| OpenJPEG | 8bb19dc1aeecb104ce2ed3493d41fe131fc681e0 | OpenJPEG 6c4a29b00211eb0430fa0e5e890f1ce5c80f409f plus upstream buffer-stream patch |
| QCMS | 2ae4ee72334782928210ba4050e3e77d9b2d35be | qcms 0.3.0 and wasm-bindgen 0.2.100 from wrapper Cargo.lock |
| JBIG2/CCITT | 0b32db6d0eaf94844d46e38828ad4e0b7e36cb55 | PDFium 0455e822ded1a5537d826703988e986a33d2d4a1 |
| QuickJS | b62f7cd527363ca2c1fe7467f274bc9acbf78c24 | QuickJS 3d5e064e9dd67c70f7962836505a7fa067bf0a4e plus upstream sandbox patch |

The JBIG2 wrapper includes build-only fixes made after PDF.js's binary update;
decoder sources are unchanged. This is a tested replacement candidate, not a
claim that the original binary was produced from this exact wrapper/toolchain.
Other pins were traced through the PDF.js binary-update history and wrapper
Dockerfiles. Full pins, source URLs and license evidence are in the inventory.

Outputs: source-arm64/ holds the stripped source-built Sherpa library plus the
AAR's arm64 runtime; sherpa-onnx-sys resolves both Rust link inputs from this
one SHERPA_ONNX_LIB_DIR directory. source-ocr/ holds six
LSTM loader/WASM files; source-pdf/ holds four codec pairs and fallbacks;
pdf-worker-work/build/generic-legacy/ holds the matching PDF.js runtime set.
Each output directory has source-receipt.json with source pins and output hashes.
Those hashes describe a local build, not an independently reproduced reference.

Validation in this stage:

- Native recipe rebuilt Sherpa against the pinned AAR's headers and runtime —
  the changed headers recompiled the core, so this is not a bare relink, but it
  reuses the existing checkout and toolchain and is not a second clean native
  build. The stripped library passes arm64/16 KB ELF checks. An F-Droid-style
  build with SHERPA_REQUIRE_SOURCE=1 and SHERPA_ONNX_LIB_DIR produced an
  unsigned APK that passes verification; its packaged ORT bytes match the
  pinned Maven artifact and its Sherpa bytes match the source-built output.
  The host environment remains non-hermetic; clean-room reproduction stays a
  later gate.
- OCR recipe rebuilds its disposable work tree from source. All three variants
  recognize the English and Arabic fixtures correctly. The Arabic fixture is
  our synthetic line, “مرحبا بكم في عالم القراءة”, rendered with the repository's
  OFL Noto Naskh font; no user document is involved. Upstream LSTM link steps emit
  warnings for exported legacy/orientation/SSE symbols. The exercised LSTM APIs
  pass; this does not validate those unused APIs or Android worker loading.
- All four PDF codecs and matching worker build. JPEG2000, JBIG2 and CMYK fixtures
  from the pinned PDF.js checkout render pixel-identically to the current npm
  package using the same Node rasterizer. Tests assert the new JPEG2000/JBIG2
  WASM decoders actually load, compare QCMS ICC color conversions, and initialize
  QuickJS with an arithmetic assertion. These are focused compatibility checks,
  not a full PDF corpus or Android sandbox test. Node-only browser API polyfills
  come from PDF.js's existing locked core-js dependency.

The [source staging pass](#source-built-pdf-and-ocr-runtime-2026-11-05) now uses
the rebuilt PDF API, worker, viewer and matching codecs together. The local
emsdk bootstrap uses upstream prebuilt FLOSS tools. F-Droid toolchain selection
and clean-build environment pinning remain buildserver gates.

### Dependency and notice inventory for review

[android-source-inventory.json](android-source-inventory.json) keeps the
hand-gathered review evidence standard tools cannot regenerate: source/license
hashes for the native/WASM projects, Sherpa's fetched subprojects, OCR submodule
pins, model archives and font/data evidence, plus the reviewed lockfile hashes.
Its former bulk Rust/npm/Maven package listings were replaced on 2026-11-03 by
the standardRefresh commands stored in the file: cargo metadata for the resolved
Android graph, npm sbom for CycloneDX npm output, and gradle dependencies for
Maven candidates from universalReleaseRuntimeClasspath. Regenerated listings are
declarations and review candidates, not a claim that every package/file is
shipped or licensed correctly. The two local Rust plugins inherit the
repository's original-code MIT scope but do not declare a license in their own
Cargo manifests.

Notice bundle contents, as shipped in every APK since this stage
(owner-approved 2026-11-03). `assets/licenses/android-third-party-notices.md`
carries the combined-work statement, verbatim license texts from pinned
sources, the Kareem model card and per-package attribution. After `npm ci`
and the shared source build above, regenerate and verify the committed notice:

~~~bash
npm run prepare:license-notices
npm run prepare:license-notices -- --check
~~~

The notice command uses the active r30 Sherpa dependency tree and verifies
the committed ORT evidence under `src-tauri/licensing/onnxruntime/`. If those
files are missing, restore them from the checkout. Generation uses the exact
verified bytes. The command separately downloads the hash-pinned Supertonic
and Kareem archives as needed to extract their license evidence. npm attribution
uses the lockfile and version-specific license declarations where the lockfile
omits them. Review
the notice diff before committing. Ordinary builds package the committed file.

CI now gates on this equality: the `build-android` job runs the `--check`
after each release build, so a change that alters the regenerated output —
including version bumps, which change the app's own entry in the license
list — fails CI instead of surfacing only in a fresh-source verification.
Regenerate the committed notice in the same PR whenever such a change lands.

| Group | Retain with each release |
| --- | --- |
| Papercut/eSpeak/Piper | Original MIT notices, eSpeak/ucd GPLv3 texts and source-header grants, Unicode data notices, Piper MIT/uni-algo notices; exact corresponding source, patches and build instructions for the combined application |
| Sherpa/ORT | Apache/MIT texts and ORT ThirdPartyNotices plus cmake/deps.txt; Eigen MPL2 and per-file BSD/Apache/MINPACK notices, OpenFst/Kaldi Apache notices, KissFFT BSD, JSON MIT, sentencepiece notices and exact fetched archives |
| Rust/JS/Maven | Per-package copyright/license texts from pinned packages, including MPL-covered source files, Unicode/CDLA data terms and Apache notices; use the resolved inventory to audit final artifact contents |
| OCR | Tesseract Apache, Leptonica BSD-style, IJG JPEG, giflib MIT, libpng/libtiff/libwebp, openlibm's MIT/BSD/ISC/FDLIBM/public-domain and LGPL test notices, and zlib texts; English/Arabic trained-data Apache source license separately from MIT npm wrapper metadata |
| PDF | PDF.js/JBIG2 wrapper Apache, OpenJPEG BSD, PDFium BSD-3-Clause, QuickJS MIT and QCMS MIT source notices, alongside the published PDF.js codec notices |
| Fonts/data/models | Existing OFL/Apache font notices, PDF standard-font Foxit/Liberation notices and Libtashkeel MIT; model/voice/dictionary notices separately from inference-engine code |

PDFium's source LICENSE is BSD-3-Clause. Its JBIG2 wrapper is Apache-2.0.
The QCMS crate's MIT text is included in PDF.js's `LICENSE_QCMS`. The wrapper
checkout has a separate MIT license while PDF.js ships a BSD-style wrapper
notice. Source staging retains both wrapper notices.
CameraX 1.5.3 camera-core's official Google Maven AAR supplies
libimage_processing_util_jni.so and libsurface_util_jni.so, with Apache and libyuv
BSD notices. F-Droid permits appropriate FLOSS artifacts from trusted Maven
repositories; that does not waive license/notice review. Four Maven candidates
inherit license declarations through parent POMs rather than direct license
elements; the inventory records that distinction instead of guessing.

The inventory is not the corresponding-source archive or an APK-visible license
screen. Assemble and verify both source and notice delivery before shipping;
choosing a release-wide GPL expression remains an owner review decision.

**GPL review:** Sherpa's TTS core statically incorporates Piper phonemization and
eSpeak NG. Shared linking of Papercut to Sherpa does not remove that incorporated
GPL code. Upstream pins the eSpeak/Piper archives and their hashes in
[espeak-ng-for-piper.cmake](https://github.com/k2-fsa/sherpa-onnx/blob/v1.13.4/cmake/espeak-ng-for-piper.cmake)
and [piper-phonemize.cmake](https://github.com/k2-fsa/sherpa-onnx/blob/v1.13.4/cmake/piper-phonemize.cmake).
This also merits review for existing distributions using the same engine.

Decided 2026-11-03: the F-Droid metadata declares **GPL-3.0-only** for the
combined Android build; the repository root LICENSE.md stays MIT. The shipped
combined notice is [android-third-party-notices.md](../src-tauri/licensing/android-third-party-notices.md),
generated from pinned sources by `npm run prepare:license-notices`; its
combined-work statement reads:

> This Android application incorporates eSpeak NG and Unicode tools through
> Sherpa ONNX/Piper phonemization. These components carry GPLv3 terms, with
> later-version permission where granted. The combined distribution must satisfy
> applicable GPL terms. Papercut's original source retains MIT notices; other
> dependencies retain their notices. Matching corresponding source and build
> instructions will accompany each release.

ONNX Runtime's exact `LICENSE` and `ThirdPartyNotices.txt` evidence is committed
under `src-tauri/licensing/onnxruntime/`, recovered from source revision
`8f0278c77bf44b0cc83c098c6c722b92a36ac4b5`. The original source locations are
[`LICENSE`](https://github.com/microsoft/onnxruntime/blob/8f0278c77bf44b0cc83c098c6c722b92a36ac4b5/LICENSE)
and [`ThirdPartyNotices.txt`](https://github.com/microsoft/onnxruntime/blob/8f0278c77bf44b0cc83c098c6c722b92a36ac4b5/ThirdPartyNotices.txt).
Their SHA-256 hashes remain pinned in `verifyOrtLicenseEvidence()`; generation
fails if either file is missing or changed. The live Raw URL returned HTTP 404
during the November 18, 2026 CI investigation, so notice checks now read these exact
local bytes rather than fetching them. Other source/model preparation still
uses pinned downloads. When upgrading ORT, review its source revision, both
evidence files and hashes, the AAR pin, and regenerated notices together.
CI continues to run `node scripts/android/prepare-license-notices.js --check`.

The source package/notices must actually exist before publication. Preserve exact
Papercut/native/transitive revisions, build scripts, locks, patches and relevant
copyright/license texts; review Eigen/MPL, OpenFst/Kaldi, KissFFT and other linked
code. Do not infer “MIT only” from the root license or approve an overall F-Droid
license expression before that review.

| Model/data | Evidence and remaining issue |
| --- | --- |
| Supertonic 3 | The exact pinned archive's README distinguishes MIT sample code from OpenRAIL-M weights, despite an MIT LICENSE file. The [model license](https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE) has use restrictions. Kept 2026-11-03 as an optional download with the F-Droid NonFreeAssets anti-feature declared; the MIT-code/OpenRAIL-M-weights distinction stays in notices |
| Kokoro | Exact manifest-pinned archive contains an Apache-2.0 LICENSE. Kept 2026-11-03; its bundled eSpeak data/dictionaries and CppJieba dictionaries are in scope for the notice/source bundle mapping |
| Piper Kareem | Exact manifest-pinned archive's MODEL_CARD points dataset licensing to AliMokhammad/arabicttstrain, which could not be retrieved, and records fine-tuning from lessac. MIT repository metadata does not settle these rights. Kept 2026-11-03 as an optional download with the status disclosed in the listing, pending an upstream rights statement (owner action: ask AliMokhammad for a license declaration) |
| Libtashkeel | Embedded 4,788,213-byte unchanged model with checksum/MIT provenance in [its record](../src-tauri/tts/libtashkeel-1.5.0/README.md) |
| E5 embeddings | All three pinned [Small](https://huggingface.co/intfloat/multilingual-e5-small/raw/614241f622f53c4eeff9890bdc4f31cfecc418b3/README.md), [Base](https://huggingface.co/intfloat/multilingual-e5-base/raw/d128750597153bb5987e10b1c3493a34e5a4502a/README.md) and [Large](https://huggingface.co/intfloat/multilingual-e5-large/raw/3d7cfbdacd47fdda877c5cd8a79fbcc4f2a574f3/README.md) cards declare MIT. Retain notices for the hash-pinned ONNX/tokenizer assets; no model retraining/quantization reproduction is claimed |
| OCR data/fonts | Both installed English/Arabic data files byte-match [naptha/tessdata at 806cd9a](https://github.com/naptha/tessdata/tree/806cd9adc8c6e8abc11c782db1818c990576bebc), whose source LICENSE is Apache-2.0. Preserve that independently of npm wrapper MIT metadata, plus existing OFL/Apache font and Foxit/Liberation notices |

Model downloads being optional does not settle licensing or F-Droid labeling.
[Anti-features](https://f-droid.org/en/docs/Anti-Features/)

### F-Droid metadata draft

[fdroid/metadata/io.papercut.desktop.yml](fdroid/metadata/io.papercut.desktop.yml)
is a draft for an fdroiddata fork: License GPL-3.0-only, the NonFreeAssets
anti-feature for restricted/unclear model weights, the release binary URL, and
a build recipe that runs the real production pipeline — the Sherpa-only source
recipe, `SHERPA_REQUIRE_SOURCE=1`, then `npm run android:apk:release` — with
the unsigned APK as fdroidserver's `output`. Localized name, summaries,
descriptions and future changelogs come from the committed
`fastlane/metadata/android/` directory (English and Arabic), so the metadata
carries no duplicated listing text. The draft uses fdroidserver's canonical
format; owner placeholders and the detailed preflight are in
[fdroid/README.md](fdroid/README.md). The retained `v1.10.0` tag is historical and
does not contain this branch's packaging work; replace it for the actual release.

Owner steps before submission, in an fdroiddata fork:

1. Set `commit` to the first F-Droid release tag and, after signing-key
   validation, `AllowedAPKSigningKeys` to the certificate SHA-256.
2. The shared numeric NDK `30.0.16248370` pin is installed/resolved through
   F-Droid's tooling. Verify against the
   actual buildserver image: Node/npm and Rust
   aarch64-linux-android target availability, build-tools 35.0.0 for the
   verifier, and that gradle/maven/network fetches work under fdroidserver.
3. Resolve the preflight's 17 npm binary/archive findings and F-Droid's removal
   of the Gradle wrapper. Then repeat `fdroid lint`, scanner and clean build.
   Lint currently reports the missing public signing certificate fingerprint;
   do not hide runtime binaries with broad scanner ignores.
4. Add screenshots and per-version changelogs under `fastlane/metadata/`.

### Reproducibility protocol

`npm run check:android-reproducibility` is the developer-side gate-5 proof:
two builds of the source-only release path, each after wiping the Rust target
and Gradle build outputs, must produce byte-identical unsigned APKs. It also
checks the packaged Sherpa library against the source recipe's recorded
hash, prints a per-entry CRC report when anything differs, and keeps both APK
copies under `.cache/android-production/reproducibility/`. Expect 30-60
minutes; it is not part of CI.

Reference environment for the comparison (record what you actually use when
it changes): Linux x86-64, Node 24, rustc/cargo 1.98.1 with the committed
lockfiles, NDK 30.0.16248370, OpenJDK 17, CMake 4.4.5, Gradle wrapper as
committed. Baseline profiles are disabled as described below.

Earlier runs of this check caught the following non-determinism, now fixed:

- Tauri serializes the config's CSP *object* form through a `HashMap`, randomizing
  directive order into the embedded config and the Rust library. The CSP is a
  single string in `tauri.conf.json` — same directives, one deterministic order.
  Keep it a string.
- The `bundle.resources` *map* form has the same problem with more than one
  entry. Resources are staged through one directory mapping: `licensing/` is
  packaged as `licenses/`, holding the notices file and a copy of the vendored
  libtashkeel license (canonical file: `src-tauri/tts/libtashkeel-1.5.0/LICENSE`).
- Merged dependency art profiles produced a non-deterministic
  `assets/dexopt/baseline.prof` (upstream sherpa-onnx documents the same). The
  art/baseline profile tasks are disabled in the Gradle config; first-launch
  optimization is the trade-off. Revisit if AGP makes the merge deterministic.
- `tauri-codegen` embedded CSP hashes in filesystem traversal order. The
  owner-approved upgrade to 2.7.4 uses upstream's sorted script/style hash
  lists; the local 2.6.3 vendor patch and its Cargo override are removed.
  Commit `99aa9a23` retains that patch as a fallback if a future rollback is
  needed; do not combine it with the upgrade.

The 2.7.4 upgrade also changes runtime dependencies through `tauri-utils`
2.9.3 → 2.10.2: Brotli 8.0.2 → 9.1.1 (decompressor 5.0.0 → 6.2.0),
`cfb` 0.7.3 → 0.14.0 / `infer` 0.19.0 → 0.22.0, `ctor` 0.8.0 →
1.0.13 and `urlpattern` 0.3.0 → 0.6.0. The graph adds `dom_query` 0.28.0,
`html5ever` 0.39.0, `markup5ever` 0.39.0, `selectors` 0.38.0,
`cssparser` 0.37.0 and `cssparser-macros` 0.7.1 alongside existing versions.
Other changes include `alloc-no-stdlib` 3.0.0, `alloc-stdlib` 0.3.0,
`ico` 0.6.0, `base64` 0.23.1, `json-patch` 4.2.0, `jsonptr` 0.7.1 and
`swift-rs` 1.0.9; the old ctor/dtor proc-macro packages and `unic-*` packages
are removed. `Cargo.lock` records the complete resolution. Regenerated
notices retain the same license groups with updated package attribution.

PR #91 exposed a compatibility gap in that initial update: `tauri` 2.11.5's
test helper omits the new `AppConfig.app_directories_override` field from
`tauri-utils` 2.10.2. Production APK builds and `npm test` do not compile that
helper. The fix aligns both runtime and test dependencies to `tauri` 2.12.5,
`tauri-build`/`tauri-macros` 2.7.4, `tauri-runtime` 2.12.2 and
`tauri-runtime-wry` 2.12.3. The Android CLI also requires the matching minor
of `@tauri-apps/api`, now exactly 2.12.4. The existing CLI remains unchanged.
Rust/Cargo 1.90 is now the declared minimum; CI already uses 1.98.1.

The runtime update also moves Wry 0.55.1 → 0.57.1, Tao 0.35.3 → 0.37.2,
Muda 0.19.3 → 0.20.0, dirs 6 → 7, keyboard-types 0.7 → 0.8.3,
window-vibrancy 0.6.0 → 0.8.1 and the Windows WebView bindings 0.38.2 →
0.39.1. `Cargo.lock` records the build/TOML/Windows support changes too.
Removing the older duplicate `dom_query` 0.27 chain also removes
`cssparser` 0.36.0 and `selectors` 0.36.1; the current Android graph contains
489 package candidates and nine MPL crate trees. Notices and corresponding
source must be refreshed with this resolution. Full platform CI and device
acceptance remain necessary after these runtime changes.

Dependency validation must include the actual Rust suites, independently of
the frontend suite. On Linux, use CI's native-library preparation and loader
path for the shipping-feature suite:

~~~bash
mkdir -p src-tauri/tts/runtime/linux-x64-shared-libs
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
cargo build --manifest-path src-tauri/Cargo.toml --locked --lib \
  --features native-tts-shared,experimental-search-embeddings
node scripts/desktop/copy-sherpa-linux-libs.js
task_shared_dir="$PWD/src-tauri/tts/runtime/linux-x64-shared-libs"
LD_LIBRARY_PATH="$task_shared_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
  cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  --features native-tts-shared,experimental-search-embeddings
~~~

The native-only alignment baseline on 2026-11-04, before sorted Pagefind
ingestion, passed two fresh Rust/Gradle builds in the same checkout. Both unsigned APKs have SHA-256
`64ebe81dffa99db60ae9a16cb1ad96599359fe187798524dfc9037750354a1f0`.
The APK passes the unsigned production verifier and contains the current notices
byte-for-byte. Sherpa matches its receipt and a separate clean native rebuild:
`b50049cb13e3280c9ec58be0fc1c2040edb9850a0428629067e5cff01a7a1928`.
That was a one-environment proof; initial relocation testing exposed the
frontend blocker resolved by the later implementation/proof below.

PR [#91](https://github.com/muhannadnouri/papercut.io/pull/91)'s
[CI run 41923862017](https://github.com/muhannadnouri/papercut.io/actions/runs/41923862017)
passes all nine jobs at `83be8497`, covering the full build/test surface with
optional provider inference skipped. Reset the debug install before Pixel testing:
HTML/EPUB import and styled rendering, PDF, English/Arabic OCR, TTS voice
download/preview, conceptual search and library transfer. These runtime checks
remain required even when local compilation and reproducibility pass.

Historical baseline, before this source-build alignment: CI/release used the
prebuilt Sherpa archive, while the local proof used source-built Sherpa.
Comparing the owner's downloaded CI APK from that run with the retained
source-only APK found the same 1,723 entry names and order, with exactly two
differing entry contents:

| Entry | CI bytes | Source-only bytes | Finding |
| --- | ---: | ---: | --- |
| `lib/arm64-v8a/libapp_lib.so` | 44,996,208 | 45,000,208 | Embedded Cargo/workspace/standard-library source paths differ; matching compiler version strings alone do not establish identical build inputs |
| `lib/arm64-v8a/libsherpa-onnx-c-api.so` | 4,406,888 | 4,373,144 | Prebuilt archive uses API 21 / NDK r29 build 14206865; source recipe uses API 26 / r29-beta3 build 13846066; embedded C++ source paths also differ |

All other 1,721 entries, including ONNX Runtime, DEX, manifest, notices and
assets, match in both decompressed and compressed bytes. ZIP offsets and native
alignment padding change with the differing library sizes. The CI APK passes
the unsigned production verifier, but the APKs are **not byte-identical**:

- CI SHA-256: `c353a6c16cfac79a10c2843765f7b2f59bd2571d7913375e6eeaafae0edbaa84`
- Source-only SHA-256: `f5730bc3b5765b920719760a40c12e79f321e7bff9728a79ff11412ceee761f9`

CI/release Android build steps now run the existing pinned source Sherpa recipe
and set `SHERPA_REQUIRE_SOURCE=1` before the fixed production build, matching the
F-Droid draft's build commands. Cold builds take longer. The isolated signing
job is unchanged. The production helper selects Rust 1.98.1 and normalizes
checkout, Cargo, Rustup/standard-library and NDK paths; C/C++ compilation uses
matching file-prefix maps. `CARGO_ENCODED_RUSTFLAGS` preserves caller flags and
the three Android system-library link flags normally supplied by cargo-mobile.
Developer/debug builds retain their existing route. Unsupported platforms return
before SILMA's development-checkout fallback, allowing Android to omit that
absolute path without changing Linux behavior.

Before sorted ingestion, a fresh checkout at a different path produced a different APK:
`3b2cd353b2b1aac1c32014e2b335a0e34a177ef050757957d8746a4fe176368a`.
Only `libapp_lib.so` differs among the 1,723 entries. Its embedded frontend
includes different Pagefind 1.4.0 search-index bytes, despite identical source
HTML and other frontend assets. Both app libraries and the rebuilt Sherpa omit
the tested original checkout/home/SDK paths. Removing visible paths alone does
not establish reproducibility. A controlled rebuild in the relocated checkout,
reusing the first checkout's identical frontend output and normalized native
inputs, produces the exact same `64ebe81d…` APK with all 1,723 entry contents
matching. That isolates the observed mismatch to frontend index generation;
it does not replace a complete relocated build or an independent native rebuild.

### Pagefind upgrade review (2026-11-04)

The native alignment is committed as `be6a2d9`. The following review used
isolated experiments before the owner approved the build-only implementation
described below. Pagefind remains locked at 1.4.0; no dependency upgrade was made.

The upstream [1.5.2 release](https://github.com/Pagefind/pagefind/releases/tag/v1.5.2)
includes [PR #1104](https://github.com/Pagefind/pagefind/pull/1104), but not its
later [completion #1124](https://github.com/Pagefind/pagefind/pull/1124).
The published [1.6.0 release](https://github.com/Pagefind/pagefind/releases/tag/v1.6.0)
(November 1, 2026) includes the completion. Both versions were installed only in
temporary review directories, leaving the repository lockfiles/node_modules
unchanged.

Neither upgrade alone fixes the observed problem. The tagged 1.6.0
[`walk_for_files` implementation](https://github.com/Pagefind/pagefind/blob/v1.6.0/pagefind/src/lib.rs)
collects the directory walk without sorting, and
[`build_indexes`](https://github.com/Pagefind/pagefind/blob/v1.6.0/pagefind/src/index/mod.rs)
assigns page numbers from input order. Controlled CLI builds on identical HTML,
created in opposite file orders under fresh roots, change index bytes in all
three tested versions.

| Version | Existing CLI, reversed file creation order | Sorted sequential Node API: starter documents | Sorted API: English diacritics/filters/sorts and Arabic fixture |
| --- | --- | --- | --- |
| Locked 1.4.0 | Different bytes | 8/8 identical | 8/8 identical |
| 1.5.2 | Different bytes | 8/8 identical | Different bytes |
| 1.6.0 | Different bytes | 8/8 identical | 8/8 identical |

Each CLI corpus used four fresh directories; each sorted-API corpus used eight
fresh Pagefind processes, alternating the source directory/file creation order.
Output filenames and every output file's SHA-256 were compared, excluding logs.
These bounded checks do not establish determinism for every possible corpus.

The review recommended retaining locked 1.4.0 and replacing only
`build:search-index`'s directory-walking CLI invocation with a small script using the existing [Node API](https://pagefind.app/docs/node-api/).
Enumerate the same `dist/documents/**/*.html` inputs, sort canonical relative
paths in a fixed order, `await addHTMLFile` one at a time, preserve the existing
`/documents/...html` URLs and write to `dist/pagefind`. Check every API error and
close the service on success or failure. Retain the public npm command name.
Reach: `package.json`, the new script and focused regression checks, the shared
CI packaging selector, the script command map and this guide. No runtime search
hook, imported-document index or dependency upgrade is needed for that change.

The isolated 1.4.0 prototype preserves all three starter fragments byte-for-byte
after excluding their assigned `page_number`. Real JS/WASM API smoke checks for
1.4.0 and 1.6.0 exercised the empty query/fallback, word, quoted term, quoted
phrase and bookmarks queries, including result `id`, `data()`, URL, title and
excerpt shapes. The six query result sets match; the fallback `a` ordering
changes between versions. These are Node main-thread checks, not WebView/worker
or general search-quality acceptance.

An upgrade remains an optional separate change: the
[tagged changelog](https://github.com/Pagefind/pagefind/blob/v1.6.0/CHANGELOG.md)
describes metadata/title ranking, diacritic/phrase matching, stemming/segmentation
and automatic worker changes across 1.5/1.6. The package and upstream project
still declare MIT, and the three tagged root LICENSE files are byte-identical.
The wrapper has no ordinary dependencies; its platform binary packages change
version and newer releases add Windows arm64. This is not a transitive WASM
license/source clearance. If an upgrade is selected later, review that graph,
refresh the shipped notices/inventory and test Android/iOS worker/CSP and search
behavior before adoption. The build-only implementation keeps that graph.

Ignored evidence is retained under
`.cache/android-production/parity-review/pagefind-review/`: CLI and sorted-API
hash manifests, source-file hashes, package metadata, query results and the
experimental harnesses. The review itself did not rebuild an APK; the following
implementation stage repeats that proof. A new owner-run CI artifact is still
needed; the old artifact cannot validate the changed pipeline. Signing secrets
are not needed for unsigned comparison. Production signing and signature copying
remain later gates.

### Deterministic starter-document index build

`npm run build:search-index` now invokes `scripts/search/build-search-index.js`.
It enumerates the existing `dist/documents/**/*.html` scope, sorts relative paths
with a fixed string ordering and awaits each `addHTMLFile` call before the next.
Relative `sourcePath` values let Pagefind retain its own URL normalization,
including nested `index.html` handling. Every API error fails the build and the
service closes in a `finally` block. Output remains `dist/pagefind`; the existing
frontend, Android, iOS and desktop build commands all use this entry point.

The shared CI packaging selector includes this script. The change does not alter
runtime search hooks, imported-document FTS data, app version, dependency locks,
license decisions or signing isolation. Pagefind's internal page numbers and
content hashes can change once as ordering becomes stable; canonical starter
URLs/content are retained. Check tied-result ordering during device acceptance.

The focused regression checks use four fresh processes/directories with opposite
file creation orders and compare every generated index file's SHA-256. They also
compare real CLI/API fragments, excluding assigned page numbers, for nested index
pages and filenames with spaces/Unicode. Other checks cover sequential ingestion,
empty input, API-reported errors/rejections and service cleanup. Full frontend
validation passes (98 files, 776 tests passed, one existing skip), the production
frontend build passes, and targeted ESLint has zero warnings. The actual Bash CI
selector passes new-script routing and three controls; only its shared path list
changes. Final APK results follow.

Rebuilding native inputs in the relocated checkout exposed a second blocker:
the shipped Sherpa sections matched, except for `.note.gnu.build-id`. Before
stripping, the symbol/debug metadata differed, including ThinLTO symbol suffixes;
the linker had already included those differences in its build ID. The source
recipe now passes `-Wl,--strip-all` at shared-library link time, before build-ID
calculation, rather than relying only on post-link stripping. A build ID is still
retained. This production recipe also leaves its intermediate shared library
stripped; separate unstripped debug artifacts are not produced. Comparing the
final library's sections to the earlier shipping output
shows that only the build-ID section changes; other section bytes, including
executable code, dynamic symbols and unwind data, are preserved. Link probes
from both checkout locations produce identical outputs. Final recipe/APK proof
below uses the actual post-strip outputs, not those probes. See
[LLD's ELF writer](https://github.com/llvm/llvm-project/blob/llvmorg-21.1.0/lld/ELF/Writer.cpp)
for the build-ID calculation over linker output.

Final proof on 2026-11-04: two fresh Rust/Gradle builds in the original checkout
and one fresh Rust/Gradle build in a relocated checkout produce byte-identical
unsigned APKs, SHA-256
`4cf48620c35f6949030525178b79574a0c5c611668e930d94f2a06472d161c20`.
All 1,723 APK entry names/order/contents match; all 84 frontend file hashes,
including 14 Pagefind files, match. The relocated checkout regenerated its own
frontend and rebuilt Sherpa from the pinned sources with fresh native build
outputs, then used the final linker setting. No compiled native library or
frontend output was copied from the original checkout for this final proof.

The actual source recipes in both locations produce Sherpa SHA-256
`3936e1f978f0294ef488f2494dcb95cd19f81d9191912753a21bf7c5ba825fb8`.
The packaged library matches that receipt; the pinned Maven ORT bytes are
unchanged. The unsigned production verifier passes 1.10.0 / 1010000 and the APK
contains the current notices byte-for-byte. Five packaging/source-state
self-tests pass. Report and relocated APK:
`.cache/android-production/parity-review/sorted-index-proof/`; the original two
APKs remain under `.cache/android-production/reproducibility/`.

This is a same-host, same-toolchain relocation proof. Both checkouts share the
Cargo/Rustup/SDK homes and the installed npm dependencies; verified source/archive
inputs were reused, rather than downloaded independently. The later CI comparison
below adds another host; neither check establishes fdroidserver or production-
signature reproducibility. Regenerate evidence for v1.10.2 after the planned
testing/merge and version bump; these proofs are still for 1.10.0.

### CI/local artifact comparison (2026-11-04)

[CI run 41964028402](https://github.com/muhannadnouri/papercut.io/actions/runs/41964028402)
passes all nine jobs at head `b151cc5f`, including checks, Android, iOS,
Linux/Windows/macOS Intel/ARM and SILMA Linux CPU. Android's production build,
unsigned verifier and transfer callback tests pass; optional provider inference
is skipped as expected. PR #91 remains open/draft; no merge was performed.

The owner's supplied `papercut-android-release-unsigned-apk` sample passes the
local unsigned verifier (1.10.0 / 1010000). It has the same 1,723 entry names/order
as the retained local reference, with exactly one differing entry:
`lib/arm64-v8a/libapp_lib.so` (CI 44,989,592 bytes; local 44,989,464).
Sherpa, ONNX Runtime, other packaged assets, DEX, manifest and notices match. The CI APK
SHA-256 is `99132381fc7e3eacd848554027ddc811284517a8a665dd2e5200b90f7d8cae23`;
the unstamped local reference remains `4cf48620…` above.

The remaining input difference is the compile-time build stamp in
[`library_transfer/diagnostics.rs`](../src-tauri/src/library_transfer/diagnostics.rs):
`option_env!("GITHUB_SHA")` populates the optional transfer diagnostic `build`
field. Local builds had no value; this PR job embeds GitHub's synthetic merge
revision `a5f4d82d6dd6b993a0dee376ee70fcd9540cd10c`. The job log confirms that
checkout. Its Git tree is exactly the same as head `b151cc5f`:
`d8ed83c41ecc94b552c216298b6f8dff7db6ea30`. Different source content is therefore
not responsible for this comparison's mismatch.

A local diagnostic production rebuild, changing only `GITHUB_SHA` to that CI
value, produces the exact same APK as the supplied CI sample:
`99132381fc7e3eacd848554027ddc811284517a8a665dd2e5200b90f7d8cae23`.
This establishes a cross-host artifact match with the same revision-stamp input.
It uses the existing local compilation cache with Cargo's environment dependency
tracking; it is not another two-fresh-build proof or an fdroidserver run. The
original two clean reference APKs are retained separately. The GitHub artifact
metadata was checked, but the artifact ZIP was not independently downloaded;
the binary comparison uses the owner's supplied APK.

That verification pass changed no builder or diagnostics code and is committed
as `ef16d94c`. The owner then approved the revision contract below. The old CI APK
remains useful historical evidence; a new CI run is needed for the implementation,
which also reaches the desktop/iOS packaging wrappers. After that, validate the
real fdroiddata/buildserver recipe and complete production signing, Pixel
acceptance and the release-specific metadata/source archive work.

Ignored report, run metadata and matched-stamp APK:
`.cache/android-production/parity-review/ci-41964028402/`.

### Production source-revision contract

The transfer diagnostic `build` field now reads `PAPERCUT_BUILD_REVISION`.
`scripts/lib/build-revision.js` supplies that input through Android production,
desktop packaging, iOS archive/export and unsigned iOS device-check wrappers.
Local production commands, CI/release jobs and the F-Droid draft therefore use
the same resolver without changing the public npm command names. No GitHub
variable is needed to construct the diagnostic revision.

- A checkout with a root `.git` directory or worktree `.git` file uses the full
  checked-out commit ID. Parent repositories and inherited `GIT_DIR`,
  `GIT_WORK_TREE` or `GIT_COMMON_DIR` do not select a different source identity.
- An explicitly supplied `PAPERCUT_BUILD_REVISION` must be a full 40-character
  hexadecimal revision for this SHA-1 repository. It is canonicalized to lowercase
  and must match the checkout when Git metadata is present. A broken checkout
  fails rather than silently accepting an override.
- An exported source tree without `.git` requires that explicit revision from
  the verified release's source metadata. The corresponding-source archive's
  `MANIFEST.md` already names the application commit; use the metadata matching
  the actual exported application source, rather than an unrelated tag/history.
- Official production wrappers fail when the required revision is missing or
  invalid. Direct developer Cargo/Tauri/debug builds can omit it; their diagnostic
  field is then null. The runtime JSON shape, app version and transfer protocol
  are unchanged.

For a source export, set the value before the existing production command:

~~~bash
# Replace this placeholder with the full application commit from the release metadata.
export PAPERCUT_BUILD_REVISION='<full-40-character-application-commit>'
bash scripts/fdroid/build-android-release.sh
~~~

A Git checkout needs no export: the resolver supplies its actual `HEAD`. For PR
builds that can be GitHub's temporary merge commit. Do not substitute the branch
head when different code was checked out. Builds with different embedded commit
IDs can legitimately have different APK hashes even when their file trees match.
Compare the same revision for reproduction, especially the final v1.10.2 release
tag. The stamp describes the checkout base; it does not certify uncommitted
changes. Official releases still use clean tagged source. An export's supplied
label is not a substitute for verifying source/archive integrity.

Validation includes real temporary Git checkouts, detached worktrees, exports
inside parent repositories, inherited Git path variables, malformed/mismatched
values and missing export metadata. Packaging-boundary checks cover all callers.
Full frontend tests pass (99 files, 785 passed, one existing skip), the production
frontend build and targeted ESLint pass, and the shipping-feature Rust suite
passes (332 passed, nine existing ignores). The final focused resolver/caller
checks pass (25 tests), including the refined Git-marker detection.

Two fresh Git-checkout Rust/Gradle APK builds and one fresh source-export
Rust/Gradle build without `.git` are byte-identical, SHA-256
`2e81c7678e0152a7fa3ae08cbd8003282e6ebf77a59990079b5a57e9adac26a6`.
All 1,723 APK entries, 84 frontend files and 14 Pagefind files match. The Git
builds used ambient `GITHUB_SHA=a5f4d82…`; the export used a different GitHub
value and supplied the same project revision explicitly. The APK embeds project
revision `ef16d94ca266457fb2d9e72fdbc9b40144a957db`, excludes those ambient GitHub
stamps, matches the current notices and passes unsigned production verification.
The verified Sherpa/ORT pair was reused unchanged; no C++ rebuild was needed.

These are uncommitted working-tree review candidates based on checkout
`ef16d94c`, not published releases or proof that that commit alone contains the
implementation. The export was assembled from that base plus the same reviewed
changes. Both builds share the host/toolchain/dependency homes; an independent
CI/F-Droid/signature check is still needed. Report and retained export APK:
`.cache/android-production/parity-review/revision-contract/`; the two clean Git
APKs remain in `.cache/android-production/reproducibility/`.

Committing changes updates the embedded checkout revision and therefore the APK
hash. The implementation is committed as `eb56a893` and its full CI/result comparison
is recorded below. For an exact CI comparison, build the actual checked-out CI commit (including
a PR merge commit), or use its matching source export and declared revision.
A checkout override naming another commit is deliberately rejected even when
both commits have the same tree. Final release reproduction uses the v1.10.2
release commit after the planned testing/merge/version bump. The actual F-Droid
buildserver, production key/signature and Pixel acceptance gates remain open.

### Committed revision CI and cross-host APK match (2026-11-05)

[CI run 41987142956](https://github.com/muhannadnouri/papercut.io/actions/runs/41987142956)
passes all nine jobs at head `eb56a893`. The checks job passes 785 frontend/script
tests (one existing skip), 274 default Rust tests (four ignores), 332 shipping
Rust tests (nine ignores), lint and the existing audit policy. Android's build,
verifier and transfer tests pass; iOS simulator/device and all desktop/SILMA
builds pass. Optional downloaded-model inference is intentionally skipped. PR #91
remains open/draft; neither merge nor publication was performed.

The Android artifact was downloaded directly through the GitHub connector:
`papercut-android-release-unsigned-apk`, artifact `13397468619`. Its ZIP digest
matches GitHub's reported SHA-256
`1751bd34eb11b5537a1bd36475df5af56744c47cc8a477d4bbca94da8e52cfb9`.
The extracted unsigned APK passes local production verification for 1.10.0 /
1010000 and embeds the actual CI checkout revision
`fed3a37d0f5be9be6ee2595002bdd694cfe821b4`.

A fresh local Rust/Gradle build from an isolated Git checkout of that exact merge
commit produces the **same complete APK bytes**, SHA-256
`2cf33d0acdd9c4c05a069eb03ed96c13c630e9195bc04d4c699effcce470a752`.
All 1,723 entry names/order/contents match. The project revision was derived
automatically from Git with no revision override. Shared npm/Cargo/SDK homes and
the previously verified source-built native pair were reused; CI independently
built its native pair, whose bytes match. This is cross-host reproduction of
committed source, rather than a source-stamp experiment or an fdroidserver test.
Report, verified artifact ZIP and both APKs are under
`.cache/android-production/parity-review/ci-41987142956/`. The owner's root sample
is still the older `99132381…` APK and was not replaced.

No further app/build-code change is indicated by this run. Next is F-Droid recipe
preflight and owner signing/device acceptance. A concrete draft discrepancy needs
review: `ndk: r29` does not request the tested `29.0.13846066` pin. F-Droid's
[published r29 build log](https://monitor.f-droid.org/builds/log/ac.mdiq.Podcini.A/85)
selects `29.0.14206865`; the source recipe requires the different exact version
and fails closed. F-Droid's [metadata reference](https://f-droid.org/en/docs/Build_Metadata_Reference/)
allows full numeric NDK versions. Verify availability/installation of our exact
pin and choose the matching metadata before a real scanner/buildserver run; do
not upgrade the app toolchain merely to make an alias look consistent. No NDK
or metadata build-setting change is included in this verification pass.

**Earlier preflight (2026-11-05):** exact-pin installation and fdroidserver
resolution passed, and the draft then requested `29.0.13846066` explicitly.
That check retained the proven beta3 toolchain.
The subsequent r30 migration is recorded below.
With real fdroiddata configuration, metadata formatting passes and only the
missing `AllowedAPKSigningKeys` gate remains in lint. The clean source export
passes scanning, but `npm ci` adds 17 fatal binary/archive findings. Scanner
removal of the Gradle wrapper also needs integration work. The verified CI APK
passes the known-class/signing-block scan, which does not clear those source
findings. See [preflight evidence and execution gates](fdroid/README.md).

### Shared r30 toolchain (2026-11-05)

All app-owned Android builds select `30.0.16248370`. CI/release install the
revision from the shared script constant and key their Rust caches by it.
The Android wrapper and Sherpa recipe check the exact installed revision,
including when the directory comes from F-Droid's environment. The Gradle and
F-Droid declarations are checked against the same constant. The SDK platform,
API 26 minimum, Rust version, Gradle version and shipping features are unchanged.

Sherpa builds in an NDK-specific CMake directory so it cannot reuse the old
compiler cache. Native TTS debug and release validate the r30/API 26 receipt and
both link-input hashes before staging. They clear older Sherpa copies for other
ABIs from the generated app inputs. The standalone archive setup command is
for the optional x86_64 emulator inference fixture; it is not an APK build
fallback. The pinned Maven ORT runtime retains its upstream compiler provenance.

The Linux r30 archive SHA-256 is
`753611f410d002cfcd3f3dc2ef49aad532089d3180b436c060a90bf0fcb64df2`.
It matched F-Droid's signed catalog and Google's published SHA-1 before
installation. `fdroidserver` resolved the updated metadata to that installation.
See [Google's r30 downloads](https://developer.android.com/ndk/downloads) and the
[F-Droid preflight](fdroid/README.md) for the remaining recipe gates.

Local build evidence:

- Gradle resolved the installed r30 directory and all nine transfer callback
  tests passed. Both arm64 debug APKs verified their development signatures and
  carried an r30/API 26 app library. The native TTS APK carried the receipt's
  arm64 Sherpa library; the plain APK carried no Sherpa library.
- The release verifier passed manifest, arm64 and 16 KB ELF/ZIP checks. The
  packaged app and Sherpa ELF notes identify r30 build `16248370` and API 26.
  Maven ORT remains byte-identical to the pinned AAR (its own ELF note is r28,
  API 24).
- Fresh Sherpa builds in the original and relocated directories matched:
  `9f5d00a96b8b8fe87377bd251a6b845787e3baabba90e681cfdbe5c1a2d78f07`.
- Two fresh Rust/Gradle release builds and one relocated no-Git build with its
  own native rebuild produced identical unsigned APKs (1,723 entries,
  82,021,140 bytes):
  `a574f35ccdc757176edc0c8f98306ac768a771a3996cef66c7a2cf8a0134debc`.

The two local builds are in `.cache/android-production/reproducibility/`;
the relocated APK, native/toolchain evidence and debug reports are in
`.cache/android-production/r30-migration/`. These builds used the uncommitted
migration with checkout-base revision `b1b4d219`, the same Linux host and
shared toolchain/dependency caches. The relocated export declared that same
revision explicitly. The eventual commit changes the embedded revision; compare
the next CI artifact against its actual checkout. These are local proofs, not
F-Droid buildserver, production-signature or device acceptance.

The final serial frontend/script suite passed 795 tests with one existing skip.
An earlier run alongside the native builds failed the existing Pagefind
reproducibility test once: one fixture's `pagefind-entry.json` was empty. The
serial rerun passed, and the compared APKs matched with a populated index
manifest.

[PR #91 CI](https://github.com/muhannadnouri/papercut.io/actions/runs/42097081987)
passed all nine jobs for `d06270b5`. A local rebuild of the Android job's
actual merge checkout `a34dd962` reproduced its complete unsigned APK, SHA-256
`e4010e3756cb1b41e9a1b868a32c269edf271742e643cad1b273e4f80b4d0838`.
Both APKs passed the unsigned verifier. The local rebuild reused the verified
r30 native inputs, whose bytes matched the independently built CI inputs.

### Pagefind bundle write race (2026-11-05)

The pinned Pagefind 1.4.0 service can acknowledge `writeFiles()` while writes
are pending. Closing the service immediately can interrupt those writes.
[Pagefind issue #1271](https://github.com/Pagefind/pagefind/issues/1271)
describes the race, and [the 1.4.0 writer](https://github.com/Pagefind/pagefind/blob/v1.4.0/pagefind/src/output/mod.rs)
has the same missing flush.

Papercut now retrieves bytes with `getFiles()`, checks the manifest and file
paths, and awaits every Node write in a temporary directory before replacing
`dist/pagefind`. A rejected bundle or staging write leaves the previous output
in place. The regression checks cover empty and escaping output and compare
the real bundle and normalized URLs across fresh directories.

With eight concurrent fresh processes pinned to one CPU, the old path returned
success with two empty manifests and one empty `pagefind-ui.js` across 512 builds
of starter documents and test fixtures. Under the same settings all 512 fixed
builds matched their healthy reference by filename, size and SHA-256. Local
reports are under `.cache/android-production/parity-review/pagefind-write-race/`.

The full suite passed 797 tests with one existing skip, and the nine focused
tests passed on Node 22. A fresh production APK build with the writer patch
applied to `a34dd962` passed the unsigned verifier and matched the r30 CI APK
byte-for-byte at that revision stamp.

The writer fix was committed separately from PDF/OCR source staging so CI can
attribute its result to the Pagefind change.

### Source-built PDF and OCR runtime (2026-11-05)

The Android production wrapper requires source-built PDF/OCR inputs.
`bash scripts/fdroid/build-android-release.sh` builds those inputs together
with Sherpa and invokes the wrapper. Once the receipts exist, rerun just the
APK step with `npm run android:apk:release`. For a frontend-only check use
`PAPERCUT_PDF_OCR_FROM_SOURCE=1 npm run build`.

In source mode the asset step verifies both receipts and all required runtime
files before copying anything. Vite resolves the PDF.js legacy API, minified
worker and viewer to the same source build. The matching four WASM modules and
fallbacks are staged together. The upstream PDF.js codec notices are retained
with the pinned QCMS wrapper and QuickJS license files. Standard fonts and
viewer CSS remain from the locked PDF.js package. Tesseract.js keeps its locked
browser worker and English/Arabic data and stages three matched source-built
LSTM loader/WASM pairs. The Android production build also verifies the two
trained-data files against the pinned tessdata hashes.

PDF.js normally generates a fresh internal EventBus marker when Gulp starts.
The API and viewer embed it to give internal listeners priority, so two builds
of the same source can emit different JavaScript. The recipe derives the
marker from the pinned PDF.js revision in the disposable checkout and builds
both modules with that value. It checks the upstream definition before patching
so a future revision can be reviewed when that build code changes.

Local checks on Node 22.22.1 and Emscripten 4.0.15:

- The legacy API, worker and viewer matched byte-for-byte across two checkout
  paths with separate npm installs. This comparison reused the built codec
  inputs. The fresh OCR recipe reproduced the six earlier loader/WASM hashes
  and passed both languages on all three LSTM variants.
- Chromium loaded the rebuilt PDF worker, JPEG 2000 and JBIG2 decoders, and
  relaxed SIMD OCR loader. Three PDF fixtures matched the npm build pixel for
  pixel, and the English and Arabic OCR results matched. The native browser
  worker check complements the Node QCMS and QuickJS checks. The app suite
  passed 797 tests with one existing skip.
- The local unsigned arm64 APK passed the release verifier. The packaged
  `libapp_lib.so` contained all 24 checked frontend assets, including the
  source worker, four PDF WASM modules and six OCR files. The packaged notice
  also matched the regenerated file. The SHA-256 is
  `dffac24b06daabcf5ef1c73e67f9d361e0ad3086be0b62f2c6e51c4ed65954f5`.
  This is a working-tree build on `6ad16518` with the verified r30 native
  inputs. Reports are under `.cache/android-production/pdf-ocr-staging/`.

### Shared Android release and scanner preflight (2026-11-05)

[PR #91 CI](https://github.com/muhannadnouri/papercut.io/actions/runs/42110812827)
passed all nine jobs for `08986769`. The ZIP digest matches GitHub's artifact
metadata. A local rebuild of the actual CI checkout `14512202` reproduced the
unsigned APK with SHA-256
`09318b1371c90afad574dbd9de5ad1e92d3a57a35db3fc526a92fd4c4d60c4b2`.
Both passed the release verifier. The first local attempt differed only in
`libapp_lib.so` because `cssparser` embedded a generated source path from an
external `CARGO_TARGET_DIR`. Remapping that directory to
`/build/papercut/src-tauri/target` reproduced the CI output. This run predates
the new production source-mode wiring and is evidence for the npm-asset build.

The shared release command uses the same PDF/OCR recipes in CI, release and the
F-Droid draft. The draft replaces the scanner-deleted npm esbuild executable
with a build from the exact locked version and connects Tauri to trusted Gradle
8.14.3 after the scanner removes the checked-in wrapper. The scanner preflight
had one remaining fatal finding for Pagefind. See the
[F-Droid preflight](fdroid/README.md#shared-release-path-preflight-2026-11-05).

After normalizing Tesseract, OpenJPEG and QCMS compiler paths, the local
upstream-wrapper APK and the scanner-treated export's trusted-Gradle APK
matched byte-for-byte at the same `08986769` revision stamp. Both passed the
release verifier. All 1,723 ZIP entries, all 86 frontend files and all
Sherpa/PDF/OCR receipt artifacts matched. APK SHA-256
`6ce82cb9223735d5bf9764896aa57706a513cd1e4abc7e1801e078bbf36e6bc7`.
This was a same-host build of the working-tree changes with shared toolchain
and dependency caches. The manual export build retained Pagefind for this
integration check. Logs and comparison are in
`.cache/android-production/fdroid-tool-review/`.

### Source-built Pagefind (2026-11-05)

Android production builds select Pagefind 1.4.0 built from
`8c3de15a6b5ab603985d98062e748463daf42d65`. The same locked npm Node API
and sorted index writer select the rebuilt extended CLI through
`PAGEFIND_EXTENDED_BINARY_PATH`. The shared release command builds it
before packaging. The F-Droid draft removes the npm executable during its
source scan, which locally reports zero fatal findings and zero warnings.

The recipe follows upstream's browser build. It compiles the generic WASM
and all 30 language variants with the existing pinned Rust, wasm-bindgen
and Emscripten SDK's wasm-opt. A small lock patch brings the tag's stale
minicbor entries into line with the published release and pins the browser
crate to the already provisioned wasm-bindgen 0.2.100. Upstream JS builds
use their npm locks, omit optional binary packages, and share Papercut's
esbuild client and binary. The packaged notices include Pagefind's MIT text.
[Upstream release build](https://github.com/Pagefind/pagefind/blob/8c3de15a6b5ab603985d98062e748463daf42d65/.github/workflows/release.yml)

The mixed starter fixture produced the same 24 filenames as the npm
release. Index metadata, index chunks and document fragments matched.
Rebuilt JS, CSS and WASM differed from the published binaries as expected.
Chromium matched results, titles, URLs and excerpts for English, Arabic,
Chinese and fallback-language queries. Reports are under
`.cache/android-production/pagefind-probe/`.

The normal wrapper and a scanner-treated export with source-built esbuild
and trusted Gradle 8.14.3 built Pagefind independently. The generated browser
assets, all 86 frontend files including the 14-file starter index, and all
1,723 APK entries matched. Both unsigned APKs passed verification. SHA-256
`0a1b4c19ad376b7d999cab6935561f626a50498e42c3211806e58046472a0097`.
The local working-tree builds share the `022cbb4` revision stamp, one host,
toolchain caches and previously verified Android native and PDF/OCR outputs.
The upstream APK also passed the F-Droid APK scanner.

The PR run for the preceding commit stopped at Chromium fixture timeouts
before the Android job started. The workflow now runs those four test files
serially in a separate step with the same assertions and timeouts. Both
updated steps passed locally with 797 total tests and one existing skip.
[PR CI log](https://github.com/muhannadnouri/papercut.io/actions/runs/42139902278/job/127637387009)

### Pagefind WASM path normalization (2026-11-06)

[PR #91 CI](https://github.com/muhannadnouri/papercut.io/actions/runs/42142469659)
passed all nine jobs for `340c7ce9`, including the serial Chromium fixtures
and the source-built Android APK. The downloaded APK and a local build of
the same CI merge commit `0b7a954e` both passed the unsigned verifier. They
matched in 1,722 of 1,723 ZIP entries. Inside the differing app library,
the English and fallback Pagefind WASM modules contained absolute Cargo
registry paths from their respective build machines. The other 84 embedded
frontend assets matched. The earlier same-host builds shared a Cargo home.

The Pagefind browser build now remaps the source cache to
`/build/papercut-pagefind` and Cargo home to `/cargo`. The recipe checks
every optimized WASM module for valid WebAssembly and for those host paths
before compressing it. The production wrapper requires a receipt recording
the normalized prefix. Rerun `bash scripts/fdroid/build-android-release.sh`
to refresh older staged Pagefind binaries before comparing APKs.

Two local exports of `b16c7fb3` with this change used separate Cargo homes
and fresh Pagefind target directories. All 41 vendor files, including
all 31 WASM variants, matched byte-for-byte. The normalized modules also
passed the same six-document Chromium fixture as the npm release, with
matching search results, titles, URLs and excerpts. The builds shared the
pinned toolchain and cached dependency downloads.

Both exports also produced verified, byte-identical unsigned arm64 APKs.
All 1,723 ZIP entries and 88 frontend files matched. SHA-256
`9c368698a3786aa77af1d9acfd9cb225f8087ee066fc900c01b9d87b48542038`.
The two builds used the same `b16c7fb3` revision stamp and reused the
verified Sherpa, PDF and OCR inputs. Reports are under
`.cache/android-production/pagefind-paths-kOT7Om/`. The committed fix then
passed all nine PR CI jobs. A local rebuild of the exact CI merge `a2e72e1`
matched its unsigned APK byte-for-byte. See the
[F-Droid preflight and input review](fdroid/README.md#unsigned-buildserver-preflight).

The clean unsigned build in the fdroiddata CI image matched the same CI APK.
The next release gate is owner signing and device acceptance. Follow section 2
for the key and section 3 to sign and install the candidate. Complete runtime
and increasing-version update acceptance before merging. Then prepare v1.10.2,
regenerate its source archive, and complete fdroiddata lint, scanner, build and
signature comparison for the release tag. Resolve the recorded licensing and
listing follow-ups before submission.

### Production signature comparison

Once you have the upstream signed release APK and a matching unsigned
rebuild, run the following comparison. The signature-copy step uses the
signed APK and its public certificate. The private key stays with the signer.

~~~bash
pip install apksigcopier reproducible-apk-tools
apksigcopier copy released.apk repro-1of2.apk rebuilt-signed.apk
sdk_root="${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_HOME or ANDROID_SDK_ROOT}}"
"$sdk_root/build-tools/35.0.0/apksigner" verify --print-certs rebuilt-signed.apk
node scripts/android/verify-android-apk.js rebuilt-signed.apk
cmp released.apk rebuilt-signed.apk
~~~

`copy` takes the signed APK directly. If signatures were extracted into a
directory instead, use `apksigcopier patch sig/ repro-1of2.apk rebuilt-signed.apk`.
See [apksigcopier's command examples](https://github.com/obfusk/apksigcopier#copy-extract--patch).

If comparison tools report differences only in ZIP padding, align with
reproducible-apk-tools' zipalign `--pad-like-apksigner` and 16 KiB page size
before copying. A mismatch blocks publication for the shared-signature route.

## 6. Security review for this pass

- Production signing uses a separate protected job on a fresh runner. Ordinary
  CI and build processes never share its runner or signing environment. No npm
  install, compilation or build cache runs in the signing job. The key is created
  after input verification, stored with restrictive permissions and removed
  before signed-output verification, including on signing failure. This closes
  the background-process exposure possible with build/sign on the same runner.
- Android build checkout explicitly names refs/tags/; signing checks out the
  build's resolved commit to avoid a moved tag changing its verification code.
  GitHub Environment
  reviewers/ref restrictions remain owner configuration; repository code cannot
  make an untrusted workflow safe merely by adding signature checks.
- Verifier subprocesses use argument arrays without a shell. Duplicate APK
  entries, wrong ABI, malformed ELF headers, unexpected certificate and debug
  builds fail. Native ZIP entry names exclude paths/wildcards before unzip.
- Android archive SHA-256 checking is retained for the emulator fixture. APK
  builds reject stale source receipts or changed native inputs before staging.
  Complete source provenance and reproducibility still need independent
  validation.
- Actions in the Android signing job are pinned to their resolved immutable
  commits, with matching pins for shared actions in CI. Other references retain
  their existing versions.
- Packaging changes add no application network permissions, telemetry or
  user-data formats. The approved Tauri alignment changes npm/Rust dependencies
  as recorded above; it does not enable `appDirectoriesOverride`.
- Source recipes use full Git pins, tracked/untracked source checks and existing
  lockfiles. Subprocess arguments do not invoke a shell; upstream build scripts
  still execute trusted source/build dependencies. PDF npm lifecycle hooks are
  disabled. Disposable work trees and the changed Emscripten compiler-cache
  location stay in the ignored project cache; they never stage files into the
  app automatically or use signing secrets. Build output receipts are evidence
  of what ran, not a security attestation. Final clean environments and dependency
  vulnerability/scanner checks remain release gates.

Artifact checks verify expected packaging/identity, not the absence of malicious
code. The earlier packaging pass's npm audit reported no high/critical findings and 14 moderate package
reports tracing to a minimatch denial-of-service advisory in the lint dependency
chain. That was an existing development-tool issue. The Tauri alignment was
audited separately with CI's cargo-audit 0.22.2 policy: zero blocking findings,
with the same ten nonblocking warnings as the previous lockfile against the
same RustSec snapshot. The existing RUSTSEC-2026-0235 waiver is unchanged;
the all-features/all-targets guard confirms its rkyv 0.7 edge remains inactive.
On November 9, 2026, CI additionally waived `RUSTSEC-2026-0459` (the C SQLite
bundled through rusqlite's active `bundled` edge) pending a dedicated rusqlite
0.41 migration; triage and removal conditions live in docs/library-transfer.md.
That is current audit policy, not a retroactive change to the findings above.
This is not a warning-free dependency graph or a fresh npm audit claim.
Build-tool environments have separate dependencies.
[GitHub Actions secure use](https://docs.github.com/en/actions/reference/security/secure-use)

## 7. Remaining acceptance sequence

1. [x] Owner generated the real production key and validated its certificate
   (2026-11-09). The `android-release` GitHub environment is configured with the
   four secrets from section 2 (`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEY_ALIAS`,
   `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_PASSWORD`) plus the
   `ANDROID_SIGNING_CERT_SHA256` environment variable holding the public
   certificate fingerprint. Unsigned APK checks and disposable-key signing
   verification already pass. First production version/tag: v1.10.2.
2. [x] Codify native/WASM source recipes and focused local checks; prepare a
   transitive declaration/source inventory and proposed notices for review.
3. [ ] Licensing decisions recorded 2026-11-03: GPL-3.0-only declaration for the
   combined Android build (root LICENSE stays MIT), Kareem kept with disclosure
   pending an upstream rights statement, Supertonic kept with NonFreeAssets.
   The notice bundle is assembled and ships in every APK
   (`assets/licenses/android-third-party-notices.md`, verifier-enforced;
   regenerate with `npm run prepare:license-notices`), and the
   corresponding-source archive tooling is in place: `npm run
   prepare:source-archive` bundles the pinned eSpeak NG/Piper archives,
   the nine MPL-2.0 Rust crate trees, the shipped notices and a manifest
   naming the release commit (deterministic output). Regenerate after the final
   release commit so its manifest identifies the source actually being released.
   Remaining at release time: owner attaches the archive, tracks the upstream
   Kareem reply, and reconciles the QCMS notice if rebuilt PDF assets ever
   ship. Retain current features until any remaining licensing trade-off is
   decided.
4. [x] CI, release and the F-Droid draft use the same Sherpa, PDF/OCR and
   Pagefind source recipes. The clean fdroiddata CI image passed both scans
   and matched the GitHub APK, and the same checks were repeated for the
   release tag: the v1.10.2 buildserver-style clean build passed the dexdump
   and signing-block scans (2026-11-10). Confirm the inputs with F-Droid
   reviewers during their build of the submitted metadata.
5. [x] Reproducibility protocol in place (see the section above):
   `npm run check:android-reproducibility` proves fresh-compile reproducibility
   on one environment, with both APK copies retained. Sorted Pagefind ingestion
   and link-time native stripping now also pass a fresh relocated-checkout proof.
   CI/local APK bytes also match when the same diagnostic revision stamp is
   supplied. The shared production resolver now declares that stamp consistently
   and passes Git/source-export APK comparison. The committed implementation also
   passes full CI and byte-identical local reproduction of the actual CI commit.
   Exact F-Droid r30 installation/resolution is verified with the numeric pin.
   The pinned F-Droid CI image reproduced the committed GitHub APK. The release
   proof is complete for v1.10.2: the disposable buildserver workspace rebuilt
   the tag in the pinned official CI image and its unsigned APK matched the
   release workflow's unsigned signing input byte-for-byte (`cmp` clean,
   1723 ZIP entries, SHA-256 3d312ebbc4c7cc297731fa721cdf570c8674c3f9e54729a4d5bc86207f3fc9de),
   the production signature was copied by the protected signing job, and the
   published signed APK passes certificate verification against fingerprint
   ffb4979cfe0b5e7ecd9051252aa55baee5ffaa46f32611b21aea4778c2398eb9
   (1.10.2 / 1010002).
6. [ ] On Pixel 6 and another Pixel: install after resetting the debug test app;
   test import/open-with, bookmarks, English/Arabic OCR, scanner, voice
   download/preview, Arabic preprocessing, conceptual search, audiobook generation
   and background/lock-screen playback.
7. [ ] Install a higher-code production candidate with the same key; verify
   documents/bookmarks/audio survive. Include de-Googled Android and a 16 KB
   environment, plus an API 26 emulator when available; Pixel 6 alone does not
   establish those results.
8. [ ] Metadata draft ready at
   [fdroid/metadata/io.papercut.desktop.yml](fdroid/metadata/io.papercut.desktop.yml),
   pointing at v1.10.2 with the fastlane changelogs committed. Remaining: add
   screenshots, fill `AllowedAPKSigningKeys` with the validated production
   certificate SHA-256
   (ffb4979cfe0b5e7ecd9051252aa55baee5ffaa46f32611b21aea4778c2398eb9),
   resolve the [preflight findings](fdroid/README.md), copy into an
   fdroiddata fork, verify buildserver assumptions, then repeat lint/scanner/clean
   build, submit and address review. Do not hide runtime binaries with broad
   scanner ignores.
9. [ ] Rehearse the next update through F-Droid before announcing availability.

Earlier packaging/source-probe validation: 14 shipping/staging regression checks
and four APK verifier self-tests pass; targeted ESLint, whitespace, workflow YAML,
document links and metadata
length checks pass. A full production APK build succeeds. Its cleaned APK passes
unsigned verification, post-build signing and certificate verification with a
disposable key; wrong-certificate and signed-as-unsigned checks reject as expected.
The test key/password file was deleted. The source-built native pair packages
correctly, and all three source-built OCR cores pass English/Arabic smoke tests.
The current source-recipe stage additionally passes its revision/edit rejection
self-test, targeted zero-warning ESLint, a fresh disposable-tree OCR rebuild and
all four PDF codec builds with a matching worker. Three PDF rendering fixtures,
QCMS conversions and QuickJS initialization pass against the pinned reference.

The 2026-11-04 Tauri alignment passes the default Rust suite (274 passed,
four ignored) and shipping-feature suite (332 passed, nine ignored), plus full
`npm test` (96 files, 765 passed, one skipped), `npm run build`, script ESLint
with zero warnings, four APK verifier self-tests and ten targeted
Sherpa/reproducibility/notices/archive tests. All nine Android library-transfer
Robolectric tests pass against the upgraded Tauri Android library. Notices
`--check` passes.
Two review source-archive runs are byte-identical, with all nine MPL crate
trees and matching lockfiles/notices verified. The review archive is
`papercut-android-1.10.0-tauri-align-review-sources.tar.bz2`; regenerate the
release archive after the final source commit so its manifest points to the
committed inputs. Two fresh source-only APK builds pass the byte comparison
described above; the unsigned production verifier and packaged notice-byte
checks pass. The earlier OCR/PDF source probes were not rerun for this
upgrade. Production-key validation, second-environment/signature-copy proof,
new-pipeline CI and Pixel runtime results remain explicit gates.

[Submission guide](https://f-droid.org/en/docs/Submitting_to_F-Droid_Quick_Start_Guide/),
[listing format](https://f-droid.org/en/docs/All_About_Descriptions_Graphics_and_Screenshots/)

The 2026-11-04 native build-alignment pass additionally passes full frontend tests
(97 files, 769 passed, one skipped), frontend production build, zero-warning
script ESLint, packaging/source self-tests, and the full shipping-feature Rust
suite (332 passed, nine existing ignores). Workflow YAML, unchanged signing/job
structure, Android path selection and identical CI/release/F-Droid build commands
were checked. The clean Sherpa rebuild and two fresh same-checkout APK builds
pass. That native-only pass's failed relocation was superseded by the sorted
Pagefind/link-time stripping proof above. No new remote CI run, production signing
or physical-device testing was performed in these local passes. The dependency graph/notices are unchanged; notices `--check` passes.
