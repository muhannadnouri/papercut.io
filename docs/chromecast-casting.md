# Chromecast Casting Plan

Status: Desktop (Stages 1–6) merged 2026-12-09 in PR 117; release items pending. Stage 7 (Android) merged in PR 118. Stage 8 (the TV holds the book, iPhone) built on `task/cast-whole-book`; QA on phones pending.

This document is the single source of truth for casting Papercut narration to a
Google Cast device (Chromecast, Google TV, Cast-enabled TVs). It records the
design, the architecture, the risks, and a staged delivery checklist. **No stage
starts until the product owner has approved the previous stage in writing**, and
that approval is recorded in the [Decision Log](#decision-log).

## Product Goal

Play a saved audiobook on a Cast device and show a focused reader view on the
TV: the current chunk large and centered, the previous and next chunks dimmed
around it, advancing in step with the audio. Word-level highlighting is not
required.

The sender (Papercut on desktop, later Android) stays the remote control. Its
existing AudioControls, chunk highlighting, and reader follow-along keep working
while audio plays on the TV.

## MVP Boundary

In scope:

- Desktop senders: Linux, macOS, Windows.
- Saved, fully generated audiobooks only (the same rule native mobile playback
  follows today).
- Play, pause, seek (chunk previous/next and scrubbing), stop, playback rate.
- Custom Web Receiver with the focused current-chunk view.
- Device discovery on the local network and a device picker.

Deliberately out of scope for the MVP:

- Casting while chunks are still being generated (live synthesis).
- Android sender (Stage 7, after desktop ships).
- iOS sender (Stage 8).
- Official Google Cast sender SDKs, system cast button, lock-screen cast
  controls.
- Word-level highlighting on the TV (possible later with the existing
  even-spread `wordTiming.ts` estimate, still experimental).
- Casting PDF page images or the full document view.
- Queueing multiple audiobooks, multi-room/speaker groups.

## What Papercut Already Has

Casting reuses these pieces rather than adding parallel ones:

| Existing piece | Location | Reuse for casting |
| --- | --- | --- |
| Single stitched track plus chunk timing table (`audioUrl`, `audioDurationSec`, `chunks[{index, chunkId, startSec, durationSec}]`) | `src-tauri/src/native_tts/engine/playback.rs` (`prepare_native_audiobook_playback`), `src/tts/api/nativeTts.ts` | The one media file the receiver loads, and the timing table it uses to pick the current chunk |
| Time-to-chunk binary search | `src/tts/playback/playbackState.ts` (`findPlaybackChunk`, `chunkSeekSeconds`) | Same mapping on the sender (status polling) and, copied, on the receiver |
| Remote-player branch in the player hook: hand playback to an external player, poll its state, map time back to a chunk | `src/tts/hooks/useTtsPlayer.ts` (`startNativePlayback`, `updateNativePlaybackState`, `mobileModeRef`) | Cast becomes a third backend next to browser audio and native mobile audio |
| Serialized adapter API (`initialize/setSource/play/pause/seek/setRate/getState/stop/dispose`) | `src/tts/playback/nativeMobileAudio.ts` | `src/cast/castAudio.ts` exposes the same shape so the player branch barely changes |
| DNS-SD discovery adapters for Linux (Avahi over D-Bus), Apple, Android, Windows | `src-tauri/src/library_transfer/network/discovery*` (`SERVICE = "_papercut-xfer._tcp"`) | Browse `_googlecast._tcp` with the same adapters |
| rustls with a custom certificate verifier | `src-tauri/src/library_transfer/network/security.rs` | Cast devices present self-signed certificates on port 8009 |
| HTTPS static site on Netlify | `site/`, `netlify.toml` | Hosts the receiver page at `https://trypapercut.app/cast/receiver/` |

Constraints already true in the codebase:

- Stitching requires every chunk; `bundle/wav.rs` errors on a missing chunk. Cast
  inherits the "saved audiobook only" rule.
- Audio is WAV end to end; MP3 exists only for export. Cast supports WAV (LPCM),
  so no transcoding is needed.
- Sherpa-ONNX returns no word timestamps, so word highlighting would stay an
  estimate.

## External Constraints

| Constraint | Consequence |
| --- | --- |
| The Default Media Receiver only shows title, image, and progress | The focused reader view needs a **Custom Web Receiver** (CAF), registered in the Google Cast SDK Developer Console |
| Unpublished receivers only load on Cast devices registered by serial number; registration takes 5–15 minutes and a device reboot | Owner registers the app ID and a test device in Stage 0; publish before release |
| Published receivers must be served over HTTPS | Host on the existing Netlify site |
| The Web Sender SDK only runs in the Chrome browser, not in Tauri webviews (WebKitGTK, WKWebView, WebView2) | Desktop speaks the Cast v2 protocol directly from Rust (TLS to port 8009, length-prefixed protobuf `CastMessage`, JSON payloads). VLC, pychromecast, and Home Assistant use the same approach. It is unofficial |
| The Cast device fetches media itself | Sender runs a LAN HTTP server with byte-range support for seeking |
| Cast transport messages are at most 64 KB | Chunk text and timings travel in bounded windows on a custom namespace, never the whole book in one message |
| An HTTPS receiver fetching `http://` LAN URLs may hit mixed-content and Private Network Access blocks | **Stage 1 must prove** that `<audio>`/CAF media from `http://LAN-IP` plays. Text is sent over Cast messages, not fetched, to avoid the `fetch()` path entirely |

### How A Receiver Gets Onto The TV

A Chromecast never runs code sent from the phone or computer. The sender only
says "launch app `<app ID>`". The Chromecast then asks Google which web address
belongs to that app ID, loads that page in its built-in browser, and runs it.
That page is the receiver.

- **App ID:** the entry in Google's Cast SDK Developer Console that maps an ID
  to the receiver page's address. One app ID, one address, shared by every
  Papercut user. Google may charge a small one-time developer registration fee
  (historically US$5; confirm in the console).
- **Test device registration:** until the app is published, Google lets the app
  ID launch only on Cast devices whose serial numbers are registered in the
  console. Publishing lifts that.
- **HTTPS:** a published receiver address must be HTTPS with a publicly trusted
  certificate. The Chromecast loads it directly, so it must be reachable by
  every user's Chromecast.

Why it cannot be self-hosted inside the Papercut app: the address is fixed in
Google's console, the same for every user, but each user's computer has a
different private LAN address, and no public certificate authority issues
certificates for private addresses like `192.168.1.78`. So the receiver page has
to live at one public HTTPS address.

That address does not need a new server. Papercut's website
(`https://trypapercut.app`, built from `site/` and already deployed on Netlify)
can serve it at `/cast/receiver/`. It is three static files.

What Netlify sees: only that a Chromecast downloaded the receiver page. Audio
and book text never go through it; they travel directly from the user's
computer to the Chromecast on the local network.

Development before publishing: Google's docs indicate an unpublished receiver
can use a plain `http://` address, so early receiver work can be served from
the development machine on the LAN. The mixed-content question (HTTPS receiver
playing `http://` LAN audio) still needs one HTTPS test, because production is
HTTPS.

## Recommended Architecture

```text
 Papercut sender (desktop)                            Cast device
 ┌───────────────────────────────────┐            ┌──────────────────────────────┐
 │ React                             │            │ Custom Web Receiver (CAF)    │
 │  useTtsPlayer  ── cast branch ──┐ │            │  trypapercut.app/cast/       │
 │  AudioControls (cast button)    │ │            │                              │
 │  src/cast/castAudio.ts         ◀┘ │            │  CAF player ◀── HTTP Range ──┼──┐
 │        │ invoke                   │            │   timeupdate → findChunk()   │  │
 │ Rust: src-tauri/src/cast/         │            │   render prev · CURRENT · next│  │
 │  discovery.rs  (_googlecast._tcp) │            │   on low window → `need`     │  │
 │  client.rs     (Cast v2 / TLS)  ──┼─ 8009 ───▶ │                              │  │
 │    connection, heartbeat,         │  media +   │                              │  │
 │    receiver LAUNCH, media LOAD/   │  custom ns │                              │  │
 │    PLAY/PAUSE/SEEK/RATE, status ◀─┼────────────│                              │  │
 │  media_server.rs (one file,       │            └──────────────────────────────┘  │
 │    token path, GET/HEAD + Range) ◀┼───────────────────────────────────────────────┘
 └───────────────────────────────────┘
```

### Data Flow

1. User picks a device. Sender connects (TLS, port 8009), sends `CONNECT`, starts
   heartbeat, and `LAUNCH`es the Papercut receiver app ID.
2. Sender calls `prepare_native_audiobook_playback` (existing) to get the track
   path and timing table.
3. Media server starts on the interface that routes to the device and serves the
   track at `http://<lan-ip>:<port>/<128-bit-token>/playback.wav`.
4. Sender sends media `LOAD` with that URL, `contentType: audio/wav`, metadata
   (title, artist "Papercut"), and `currentTime` at the start chunk.
5. The Rust session worker sends the first text window on
   `urn:x-cast:io.papercut.reader` once the device answers the `LOAD` (the
   frontend handed it the book with `cast_set_reader` just before).
6. Receiver plays, maps its own `currentTime` to a chunk with its copy of
   `findPlaybackChunk`, and renders the focused view. Text changes with no
   network delay.
7. When fewer than 5 chunks remain ahead in its window, or after a seek outside
   the window, the receiver sends `need`; the Rust worker replies with a new
   window straight away, with no WebView round trip (it may be paused on
   Android with the screen off).
8. Sender polls media status (same cadence as native mobile) and feeds
   `useTtsPlayer`, so the desktop reader and highlights follow the TV.
9. Stop, device disconnect, or app close: sender sends `STOP`, closes the
   session, and shuts the media server down.

### Custom Namespace Protocol

Namespace: `urn:x-cast:io.papercut.reader`. JSON, versioned.

```json
// sender → receiver
{ "v": 1, "type": "window", "session": "<token>", "total": 412,
  "from": 120, "theme": "dark", "wave": "moving",
  "chunks": [ { "i": 120, "startSec": 801.42, "durationSec": 6.31, "text": "…" } ] }

// receiver → sender: next window, or the window around a time after a seek
{ "v": 1, "type": "need", "session": "<token>", "from": 140 }
{ "v": 1, "type": "need", "session": "<token>", "atSec": 2210.4 }
```

- The receiver adopts the session token from the first `window` after each
  `LOAD` and ignores other sessions until the next `LOAD`.
- `theme` (`light` | `dark`, default dark) mirrors the app theme: same
  layout, the app's light or dark colours and a matching pre-baked wave. The
  sender resends the current window when the app theme changes
  (`cast_set_look`).
- `wave` (`moving` | `still` | `off`, default still) is the cast menu's TV
  background choice: the dot wave drifting slowly (transform only), still, or
  hidden. Resent on change like `theme`.
- `atSec` exists because only the sender holds the full timing table; the
  receiver cannot map a far seek to a chunk index by itself.
- The Rust worker holds the book (`cast/reader.rs`) and answers each `need`
  whose session matches the current book; others are ignored. The book is
  bounded (200 000 chunks, 32 MB of text) and checked for finite, ascending
  timing when the WebView hands it over.

- Window size: 30 chunks, trimmed so the serialized message stays under 48 KB
  (headroom under the 64 KB limit). A single chunk too large for that limit is
  truncated for display only, with an ellipsis; audio is unaffected.
- Receiver ignores messages whose `session` or `v` does not match.
- Receiver keeps at most 3 windows in memory.

### Holding A Section

The TV keeps up to 4 hours of the book in memory, so it plays on with the phone
locked or the computer asleep. One path for every platform:

1. The TV streams the WAV, as above. Playback starts at once.
2. The app encodes a section as Opus in memory (`cast/section.rs`), from 5 minutes
   before the listener, and serves it with its text (`cast/client/hold.rs`).
3. It sends `hold`. The TV downloads both while the stream plays, then loads its
   copy at the same moment: a 2–5 second gap.
4. The app may go. An hour in, if the book is longer than the section, a live app
   repeats this. The stream takes over in between: a TV has no room for two sections.

```json
{ "v": 1, "type": "hold", "hold": "<token>", "id": "<book>", "offset": 300,
  "length": 14400, "duration": 24000, "audio": "http://…/section.ogg", "text": "http://…/section.json" }
```

- Each load carries `media.customData` `{id, offset, duration, hold?}`. The TV repeats
  it in its statuses, so a returning app knows the book and the position.
- Seeking outside the section streams again from there, then holds a new one.
- If the TV cannot hold or play a section, the stream carries on, as long as the app
  is awake to serve it.
- While it holds its own text, the TV's look changes by
  `{ "v": 1, "type": "look", "theme": "dark", "wave": "still" }`.
- The TV closes Papercut after about 20 minutes paused. It remembers its place while
  no app is connected (`localStorage`: a hash of the book, and seconds) and the next
  cast of that book resumes there, unless the app is already further on.
- While the TV holds a section the app never gives up reconnecting. A reopened app
  looks for that TV once, only joins (never launches) Papercut there, and the first
  Play of that book takes over without reloading it.
- Quitting the desktop app still stops the TV.

Measured on a Chromecast 3rd gen: 60 MB (4 hours) plays, 80 MB does not; 2 h 4 min
with no sender, no gaps. A 5-hour book was held, topped up, left and rejoined.
Encoding 40 minutes takes 1.8 s on an 8-core PC; phones are unmeasured.

### Receiver Page

- Location: `site/cast/receiver/` on the existing site, served at
  `https://trypapercut.app/cast/receiver/`. Files: `index.html`, `receiver.css`,
  `receiver.js`, and the generated `timeline.js` (below). No framework. Loads
  Google's receiver library from
  `https://www.gstatic.com/cast/sdk/libs/caf_receiver/v3/cast_receiver_framework.js`,
  which every custom receiver must use.
- What a visitor sees: the page is built for the TV. Opened in a normal browser
  it shows one line ("This page runs on a Cast device. Cast from the Papercut
  app.") and a link to the home page. It is excluded from search
  (`noindex`, not linked from the site, not in any sitemap).
- What the page contains: markup for the three-line view, styles, and script.
  No book text, no audio, no analytics, no cookies. Its only storage is the
  place in the last book (see [Holding A Section](#holding-a-section)).
  Text and audio only exist in the Chromecast's memory while casting.
- Layout: three stacked lines (previous, current, next) centered vertically.
  Previous and next at about 35% opacity and smaller type; current at full
  opacity, large, shrunk to fit the safe area (never cut; the side lines hide
  first when a long chunk needs the room); 300 ms cross-fade on change.
  Title in a small header. Respects RTL text (`dir="auto"`) for Arabic.
- TV legibility: minimum 32 px body at 1080p, high-contrast theme matching the
  app color system, 5% overscan-safe margins.
- States: idle/branding, loading, playing, paused (dimmed with pause glyph),
  buffering, error (plain message), ended.
- No copied logic. The time-to-chunk search moves into a dependency-free
  `src/tts/playback/playbackTimeline.ts` (re-exported by `playbackState.ts`, so
  existing imports do not change). `site/build.mjs` turns it into
  `site/cast/receiver/timeline.js` with Node's built-in
  `module.stripTypeScriptTypes` (Node 22.13+; the repo pins 22.22.1, and
  `tsconfig.app.json` already enforces `erasableSyntaxOnly`). The output is
  committed and the build rejects a stale copy, the same way it already treats
  locale pages. `netlify.toml` pins `NODE_VERSION` to match.

### Rust Modules (`src-tauri/src/cast/`)

- `discovery.rs`: browse `_googlecast._tcp` through the shared
  `lan::dns_sd` browser and parse Cast TXT records into
  `{id, friendlyName (fn), model (md), address, port}` with length limits.
- `client.rs`: Cast v2 over rustls. Framing is a 4-byte big-endian length plus a
  `CastMessage` protobuf with seven fields, hand-encoded on the existing
  `ring`-based rustls (Stage 1 rejected `rust_cast`; see the spike evidence). Namespaces: `tp.connection`, `tp.heartbeat`, `receiver`, `media`, and
  the custom reader namespace. One worker thread per session; commands
  serialized, matching `nativeMobileAudio.ts`.
- `media_server.rs`: `std::net::TcpListener`, HTTP/1.1 `GET`/`HEAD` only, one
  file, one random token path, strict single-range `Range: bytes=a-b` parsing
  (`206`, `416` on invalid), `Content-Type: audio/wav`, `Accept-Ranges: bytes`.
  Anything else returns `404`/`405`; a `Host` other than the bound `ip:port`
  returns `421`. Header size, connection count and timeouts are bounded. Binds
  to the address `lan::interfaces` picks for the chosen device. Lives only as
  long as the cast session.
- `commands.rs`: Tauri commands `cast_discover_start/stop`, `cast_connect`,
  `cast_load`, `cast_play`, `cast_pause`, `cast_seek`, `cast_set_rate`,
  `cast_get_state`, `cast_disconnect`. `cast_get_state` returns the same shape
  as `NativeAudioState` so `useTtsPlayer` reuses `updateNativePlaybackState`.

### Frontend (`src/cast/`)

- `src/cast/castAudio.ts`: same exported function shape as
  `src/tts/playback/nativeMobileAudio.ts`, backed by the `cast_*` commands.
- `src/cast/useCastSession.ts`: discovery, connect, disconnect, and the active
  session state the UI reads.
- `src/cast/CastButton.tsx` (+ CSS): the cast button with its device picker
  popover (one file; the picker is too small to split) (accessible menu, keyboard operable, announced state
  "Casting to <name>"). Disabled with an explanation when the audiobook is not
  fully saved.
- `useTtsPlayer`: add a `castModeRef` beside `mobileModeRef`; the start path
  picks the cast adapter when a cast session is active. Polling and time-to-chunk
  mapping are reused, not duplicated.
- `AudioControls`: renders `<CastButton />`; nothing else changes there.
- i18n: one new top-level `cast` block in every locale under
  `src/i18n/locales`, like the existing `libraryTransfer` block.
- CSP: unchanged. The webview never talks to the Cast device or media server;
  Rust does.

## Code Layout And Removal

All casting code lives in its own folders, following the existing
library-transfer layout (`src/library-transfer/`, `src-tauri/src/library_transfer/`,
top-level `libraryTransfer` i18n block). Tests sit next to the code they test.

| Owned by casting (delete the folder to remove) | Contents |
| --- | --- |
| `src/cast/` | Adapter, session hook, cast button, device picker, CSS, and their tests |
| `src-tauri/src/cast/` | `mod.rs` (state + command exports), `discovery.rs` (Cast TXT parsing on top of the shared browser), `client.rs`, `reader.rs` (the book text the worker sends the TV), `keep_alive.rs` (Android service following the session), `media_server.rs`, `commands.rs`, and their tests |
| `site/cast/receiver/` | Receiver page, CSS, JS |
| `src-tauri/plugins/cast/` | Android `mediaPlayback` foreground service while casting (wake and Wi-Fi locks, "Casting to <TV>" notification with Stop), its Robolectric test; an empty plugin elsewhere |
| `docs/chromecast-casting.md` | This plan |

Shared modules (owned by nobody, used by casting and existing features). These
are extracted from existing code first, with no behavior change, so nothing is
duplicated and removing casting leaves them intact:

| Shared module | Extracted from | Used by |
| --- | --- | --- |
| `src-tauri/src/lan/interfaces.rs` | `library_transfer/network/endpoints.rs`: interface listing (`LanInterface`, formerly `TransferInterface`), the private/link-local address policy, and network-change detection | Library transfer; casting's discovery interface |
| `src-tauri/src/lan/dns_sd/` | `library_transfer/network/discovery/` desktop backends (Avahi, Bonjour, Windows DNS-SD), their `Adapter` trait, events and status, with the service type (`&'static CStr`) and TXT pairs passed in | Library transfer (browse and advertise); casting (browse `_googlecast._tcp`). Android: `lan::dns_sd::Nsd` through the library-transfer plugin's NSD bridge, one slot per service type |
| `src/tts/playback/serializedPlayer.ts` | `nativeMobileAudio.ts`: the one-at-a-time command queue, superseded-request guard, and shared initialization | `nativeMobileAudio.ts` and `src/cast/castAudio.ts`, each a few lines on top |
| `src-tauri/src/lan/tls.rs` | `library_transfer/network/security.rs`: the certificate verifier that accepts any chain but still checks handshake signatures (`SignatureOnlyVerifier`) | Library transfer (trust comes from the PAKE afterwards); the Cast client (no sender-verifiable device identity) |
| `src/tts/playback/playbackTimeline.ts` | `playbackState.ts`: `findPlaybackChunk`, `chunkSeekSeconds` | The app and the generated receiver `timeline.js` |

Library-transfer-specific parts stay where they are: pairing, the v4 protocol,
`Mode`, its TXT record format, peer bookkeeping, endpoint policy
(`select_interface`, `parse_endpoint`, `source_address`, `bind_listeners`), and
its diagnostics trace. The cast media server does not use `source_address`: it
asks the OS which local address routes to the Chromecast (`UdpSocket::connect`
+ `local_addr`, no packets sent), which is more accurate than subnet matching.

Not extracted, on purpose:

- Library transfer's diagnostics `Trace` is built around transfer progress and
  package types. Casting logs through the `log` crate and the existing
  `logTtsDiagnostic` instead of growing a second trace system.
- TLS client configuration. Library transfer is TLS 1.3 only with resumption
  off; Cast devices need TLS 1.2. Only the verifier is shared (`lan/tls.rs`);
  each feature keeps its own few-line config so the policy difference stays
  visible.
- HTTP serving. Nothing in the app serves HTTP today, so the media server is new
  code, not a copy.

Seams: the only lines outside those folders. Each is small, listed here, and
marked with a `// cast:` comment so `grep -rn "cast:"` finds them all.

| Seam | Change | Removing casting |
| --- | --- | --- |
| `src-tauri/src/lib.rs` | `mod cast;`, `.plugin(tauri_plugin_cast::init(…))` (notification Stop → `CastState::end`), `.manage(cast::CastState::default())`, the `cast::commands::*` entries in `generate_handler!`, `stop(1 s)` on `RunEvent::Exit` so quitting stops the TV | Delete those lines |
| `src-tauri/Cargo.toml`, `licensing/android-third-party-notices.md`, `.github/workflows/ci.yml` | `tauri-plugin-cast` path dependency, its notices entry, its JVM tests in the Android job | Delete those entries |
| `src-tauri/plugins/library-transfer/` (Kotlin) | `_googlecast._tcp` in the NSD bridge's `SERVICES` allowlist | Remove it from the set |
| `src/tts/hooks/useTtsPlayer.ts` | `castModeRef` and one branch that picks `src/cast/castAudio.ts` | Delete the branch |
| `src/tts/components/AudioControls.tsx` | Renders `<CastButton />` | Delete the line and import |
| `src-tauri/src/app_reset.rs` | `CastState::stop()` before erasing, so no file stays served to a TV | Delete the call |
| `src/i18n/locales/*.json` | Top-level `cast` block | Delete the block |
| `site/build.mjs`, `netlify.toml` | Receiver `timeline.js` generation, receiver security headers | Delete those lines |

Rules that keep it isolated:

- Casting code may import from shared modules (the table above,
  `src/tts/api/nativeTts.ts`, `native_tts` playback preparation). Nothing outside
  the cast folders imports from casting, except through the seams above.
- No casting types leak into shared types. `cast_get_state` returns the existing
  `NativeAudioState` shape, so `useTtsPlayer` needs no new type.
- No new Rust or npm dependencies for the desktop MVP.
- Debugging: the Rust side logs connection stages, Cast messages (type only,
  never book text), and media-server requests (method, range, status; the token
  redacted) through the `log` crate. The receiver shows a log overlay only when
  the sender sets a debug flag in its `LOAD` custom data.

## Platform Matrix

| Platform | Plan | Reason |
| --- | --- | --- |
| Linux, macOS, Windows | MVP (Stages 1–6) | No backgrounding limits; discovery adapters exist; owner's development platform |
| Android 14+ | Stage 7 (built, owner QA pending) | Same Rust client; discovery through the shared NSD bridge (per-network browse needs API 34, older versions report `unsupported`). A `mediaPlayback` foreground service with wake and Wi-Fi locks keeps the session, the media server and the text windows going with the screen off. No Play Services dependency, so F-Droid builds keep working |
| iOS | Stage 8 (built, never run on a device) | Backgrounded apps are suspended, so the TV holds the book instead; the app must stay open until it does |

## Security, Privacy, And Accessibility

### Threat Model

Assets: the book's text and audio, and the user's computer. Trust boundary: the
local network. Everything that arrives from the network (Cast messages, HTTP
requests, DNS-SD records) is untrusted input.

| Threat | Control | Residual risk (accepted, standard for local casting) |
| --- | --- | --- |
| Someone on the same network reads the book while it casts | 128-bit random token in the media URL, server alive only during the session, first-cast notice in the UI | Media travels as plain HTTP because Chromecasts cannot trust a local certificate. A device that can sniff Wi-Fi traffic can capture it. Same as VLC, Plex local playback and other local casting |
| Someone guesses or scans for the media server | Exact token-path match, `GET`/`HEAD` only, one file, no listing, ephemeral port, bound only to the interface that routes to the chosen device, closed when the session ends | None meaningful |
| A malicious web page uses DNS rebinding to reach the media server | Token is never exposed to web content; server also rejects requests whose `Host` is not the bound `ip:port` | None meaningful |
| Malformed HTTP or Cast input crashes or exhausts the app | Strict request-line and `Range` parsing with fixed header-size limits, Cast frames capped at 64 KB, read/write timeouts, bounded connection count; all parsers unit-tested with malformed and overflow input | None meaningful |
| A fake "Chromecast" on the network | Device certificates are not verified (devices present self-signed certificates; Google's device-authentication challenge is only implemented in the official SDKs). Discovery records are display-only | A fake device the user picks receives the media URL, which a network sniffer could already capture. Device-auth verification is a Stage 9 candidate |
| Other phones on the network see or control the session | None possible: Cast has no per-sender authentication; any Cast sender on the network can see "Papercut is playing <title>" and pause it | Accepted; same for every Cast app. Title can be generic if the user prefers (setting, Stage 9 candidate) |
| Forged messages to the receiver | Receiver checks version, schema and session token; renders with `textContent`, never `innerHTML` | None meaningful |
| Receiver page tampered with or framed | Served by the existing HTTPS site; `netlify.toml` headers for `/cast/receiver/*`: CSP allowing only self and `www.gstatic.com` scripts, `frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Robots-Tag: noindex` | Google's receiver library cannot be pinned with Subresource Integrity because Google updates it in place; this is Google's required loading method |
| Logs leak book content | Logs record message types, sizes and states only; media token redacted | None meaningful |
| Supply chain | Cast client hand-written and tested. One dependency: `unsafe-libopus`, libopus translated to Rust, which only encodes the app's own audio | None meaningful |
| A web page reads a held section | Sections allow any origin, because the TV's page downloads them; the secret token path and the `Host` check still apply | None meaningful |

Operating-system prompts: macOS and Windows may ask the user to allow incoming
connections the first time the media server listens. The UI explains why before
the first cast.

- The app's own WebView CSP does not change: the WebView never talks to the
  Cast device or the media server; Rust does.
- Accessibility: cast button and picker are keyboard and screen-reader operable;
  receiver uses high-contrast large text and respects RTL.
- App reset/erase (`docs/app-reset.md`) must stop any cast session and media
  server before erasing data.

## Principal Risks

| Risk | Likelihood | Mitigation |
| --- | --- | --- |
| HTTPS receiver cannot play `http://` LAN media (mixed content / Private Network Access) | Medium | Stage 1 is a hard go/no-go on this. Fallbacks to evaluate only if it fails: Default Media Receiver with per-chunk queue titles (no focused view), or a different serving approach |
| Unofficial Cast v2 protocol breaks after a device update | Low | Stable for about 10 years and used by VLC and Home Assistant. Keep the client small; add a diagnostics trace like library transfer |
| Playback-rate changes unsupported or glitchy on some devices | Medium | Test on owner devices; hide rate control while casting if unsupported |
| Large WAV (about 170 MB per hour) stalls on weak Wi-Fi | Low–Medium | Range serving lets the device buffer progressively; measure in Stage 6 |
| Receiver app not yet published when the feature ships | Medium | Publishing in the Cast console is part of Stage 6 acceptance |
| Firewalls block the media server port | Medium | Clear error when the device reports a load failure; document the port behavior |

## Delivery Checklist

Gate rule for every stage: when the checklist is done, Claude reports evidence,
updates this document, proposes a commit message, and **stops**. The product
owner reviews and either approves (recorded in the Decision Log) or requests
changes. Claude does not begin the next stage without that written approval.

### Stage 0: Plan Approval And Prerequisites

Stage status: Complete

- [x] Research current playback, timing, discovery, TLS, and hosting code.
- [x] Write this plan with architecture, risks, and staged acceptance criteria.
- [x] Owner: register a Google Cast developer account and create a Custom
      Receiver app ID pointing at the spike receiver URL.
- [x] Owner: register at least one test Cast device by serial number and reboot
      it after 5–15 minutes.
- [x] Owner: confirm the test device models (for example Chromecast with Google
      TV, Google TV Streamer, a Cast-enabled TV).
- [x] Owner: confirm the receiver may be hosted at `https://trypapercut.app/cast/`
      (or name another HTTPS host).

Acceptance criteria:

- Owner approves the MVP boundary, platform order, and architecture above.
- App ID and at least one registered test device exist; app ID recorded in the
  Decision Log.

### Stage 1: Feasibility Spike (Throwaway)

All spike code lives in the session scratchpad or a throwaway branch, never in
`src/` or `src-tauri/src/`.

Stage status: Complete (go). B1 skipped: the HTTPS copy (B2) was ready first
and answered the same questions.

- [x] Write a bare CAF receiver that logs player events and custom messages on
      screen and renders prev/current/next from its own `currentTime`
      (spike file, not yet deployed).
- [ ] B1: register the app ID with the receiver served over `http://` from the
      development machine on the LAN; prove custom messages, the focused view,
      and text-change lag. No external host needed.
- [x] B2: point the app ID at an HTTPS copy (a Netlify draft deploy of the
      existing site, owner-approved) and prove that an HTTPS receiver plays
      `http://` LAN audio.
- [x] From the development machine, use pychromecast via `uvx` to `LOAD` a
      Papercut-format WAV served from a minimal LAN HTTP server with Range
      support (Default Media Receiver).
- [x] Repeat that `LOAD` through the Papercut custom receiver app ID.
- [x] Verify playback, seek to the middle and near the end, pause/resume, and
      `SET_PLAYBACK_RATE` 0.75 / 1.5 / 2.0 (Default Media Receiver).
- [x] Send a 30-chunk window on `urn:x-cast:io.papercut.reader`; confirm the
      receiver gets it and can send `need` back.
- [x] Measure text-change lag against audio on the custom receiver.
- [x] Evaluate `rust_cast` (license, maintenance, TLS stack, dependency count)
      against a hand-encoded client; record the decision.
- [x] Record results as Stage 1 Spike Evidence in this document.

Acceptance criteria (all must pass for go):

- HTTPS receiver plays `http://<lan-ip>` WAV on every test device.
- Seek lands within 0.5 s of the target; pause/resume works.
- Custom messages work both ways with a 30-chunk window under 48 KB.
- Chunk text change is within 250 ms of the audio boundary, by ear and by the
  logged timestamps.
- Rate change works or is documented as unsupported per device.
- Owner decision recorded: go / no-go / fallback, and the Rust client choice.

### Stage 1 Spike Evidence

Run 2026-12-08 from the Linux development machine (Wi-Fi, 192.168.1.0/24).

Test device: one Cast device found by `avahi-browse _googlecast._tcp`,
`md=Chromecast`, `ca=201221`, `ve=05`. Its media fetches identify as
`Linux armv7l` WebKit, so it is an older 32-bit ARM Chromecast, not Google TV.

Test track: no saved audiobook exists in this machine's app data, so the spike
used a synthetic track in the stitched-track format (24 kHz, mono, 16-bit PCM
WAV). It has 120 chunks of 3–9 s, 703.4 s and 33.8 MB in total. Each chunk starts
with an audible 1 kHz click so boundaries can be heard.

Media server: Python spike server, one token path, `GET`/`HEAD`, single-range
`Range`, `206`/`416`/`404` checked with curl before casting.

Default Media Receiver results (`CC1AD845`, plain `http://192.168.1.78` URL):

| Check | Result |
| --- | --- |
| `LOAD` http WAV | Plays. 5.35 s from `LOAD` to `PLAYING`, including app launch from the ambient screen |
| Seek to 350 s, 690 s, 10 s | Reported position within 0.7 s of target, measured about 0.6 s after the seek completed, so the error is mostly elapsed playback; each seek settled in about 1.8 s |
| Pause | Position frozen over 2 s; resume works |
| `SET_PLAYBACK_RATE` | 1.5 → measured 1.53, 0.75 → 0.76, 2.0 → 1.97, 1.0 → 0.98 (device-reported time over wall-clock time). Pitch preservation not yet checked by ear |
| Fetch pattern | Opens with `Range: bytes=0-`, probes the tail (`bytes=33095680-`), then requests the exact byte offset for each seek (350 s → `bytes=16777216-`). It drops connections it no longer needs. **Range support is required** |
| Request headers | No `Origin` header on media fetches, so the media server needs no CORS for audio |

`rust_cast` 0.21.0 evaluation:

| Factor | Finding |
| --- | --- |
| License | MIT, compatible |
| Custom namespaces | Supported (unknown namespaces surface as `ChannelMessage::Raw`) |
| TLS | rustls 0.23 (same as Papercut) but hardwired to the `aws_lc_rs` provider. Papercut uses `ring`; aws-lc adds a C/CMake build that complicates Android and iOS cross-compiles |
| Dependencies | Exact pin `protobuf = "=3.7.2"` (Papercut has no protobuf today) plus `rustls-native-certs`, which casting does not need because device certificates are self-signed |
| Size | About 3,400 lines |

Recommendation: hand-encode the client. `CastMessage` has 7 fields, all varints
or length-delimited strings or bytes. A focused client covering connection,
heartbeat, receiver, media and the custom namespace on the existing
`ring`-based rustls should be a few hundred lines with round-trip tests, and
adds no dependencies.

Not yet proven (Part B, needs the app ID):

- Whether an **HTTPS** custom receiver can play `http://` LAN media. The Default
  Media Receiver result above is encouraging but not proof for our receiver.
- Custom namespace round trip, text-change lag, `fetch()` of `http://` from the
  HTTPS receiver (logged by the spike receiver's probe for reference only;
  the design does not depend on it).

Spike files (throwaway, session scratchpad, not committed): `make_track.py`,
`range_server.py`, `dmr_test.py`, `rate_test.py`, `custom_test.py`, and
`receiver/index.html` under
`/tmp/claude-1000/s/325209990159/scratchpad/cast-spike/`.

### Stage 1.5: Shared Module Extraction (No Behavior Change)

Stage status: Complete; owner smoke tests pending

- [x] Move interface listing, address policy and network-change detection from
      `library_transfer/network/endpoints.rs` to `src-tauri/src/lan/interfaces.rs`
      (`TransferInterface` renamed `LanInterface`); endpoint policy stays.
- [x] Move the desktop DNS-SD backends, `Adapter` trait, events and status to
      `src-tauri/src/lan/dns_sd/`. The service type is a `&'static CStr`, so
      every pointer handed to Bonjour and Windows stays valid exactly as before.
      Library transfer keeps `_papercut-xfer._tcp`, its TXT schema (now defined
      once in `txt(mode)` and reused by `metadata`), `Mode`, peer bookkeeping and
      the Android bridge.
- [x] TXT bounds are shared constants (16 fields, 1024 bytes) instead of the
      transfer's 3 fields and 512 bytes. Transfer still rejects any record that
      is not exactly its 3-field schema, so which peers it lists is unchanged.
- [x] Tests moved with the code; added one test per backend (Linux, Apple,
      Windows) that a second service type (`_googlecast._tcp`) is accepted and
      the other is ignored, and one for the shared TXT bounds.
- [x] Extract `src/tts/playback/serializedPlayer.ts` from `nativeMobileAudio.ts`;
      `nativeMobileAudio.ts` keeps its exports and its tests pass unchanged.
- [x] Extract `src/tts/playback/playbackTimeline.ts` from `playbackState.ts`
      (re-exported, so imports do not change).

Evidence: Rust lib tests 318 passed, 4 ignored (baseline 314 + 4 new);
`cargo check` for Linux and `aarch64-linux-android` with no warnings;
`tsc -b` clean; 436 TTS tests plus playback and app-reset tests pass; ESLint
clean on touched files. Not compiled here: macOS/iOS and Windows targets (their
backend code is compiled and tested on Linux through the existing mock APIs).

Acceptance criteria:

- Diff is moves and renames plus parameters; no logic changes.
- All existing library-transfer, discovery, endpoint, native audio and
  playback tests pass unchanged, plus TypeScript and ESLint.
- Owner smoke: nearby-device library transfer still finds and pairs devices on
  Linux; native mobile playback unchanged on one Android device.

### Stage 2: LAN Media Server

Stage status: Complete

- [x] `src-tauri/src/cast/media_server.rs` as specified above: one file, token
      path, `GET`/`HEAD`, single `Range`, `Connection: close` per request.
- [x] Unit tests: full GET, HEAD, valid range, suffix range, open-ended range,
      malformed and multi-range (`416`), range past end (`416`), wrong token and
      path traversal (`404`), wrong method (`405` with `Allow`), wrong or missing
      `Host` (`421`), malformed request (`400`), oversized headers (`431`), silent
      client dropped by timeout, connection limit (`503`), drop releases the port,
      fresh 128-bit token per server.
- [x] Bind address: chosen by the caller in Stage 3 from the OS route to the
      device (see Shared Modules); tests bind loopback.
- [x] Owner-device check before the app ID exists: the Default Media Receiver
      (`CC1AD845`) played the track served by this module, seeked to 350 s, 690 s
      and 10 s (each settled in about 1.8 s), and paused/resumed. Its `Host`
      header matched the bound `ip:port`.

Evidence: 7 media-server tests pass (5 repeated runs, no flakes); full Rust lib
suite 325 passed, 5 ignored (the new ignored test is the manual device server:
`PAPERCUT_CAST_TEST_WAV=… PAPERCUT_CAST_TEST_BIND=<lan-ip> cargo test --lib
manual_media_server -- --ignored --nocapture`).

Acceptance criteria:

- All tests pass with `cargo test --lib`.
- A Cast device plays and seeks the track served by this module.
- No path other than the exact token path returns data.

### Stage 3: Discovery And Cast Client

- [x] Browse `_googlecast._tcp` through the shared `lan::dns_sd` module from
      Stage 1.5; parse and bound Cast TXT records (`discovery.rs`).
- [x] `wire.rs` (framing, hand-written protobuf) and `client.rs`: connect,
      heartbeat, launch, load, play, pause, seek, rate, stop, status,
      custom-namespace send and receive, reconnect after a dropped TLS
      connection (3 attempts, reset after any message heard), clean close.
- [x] Session worker serializes commands; status changes stored for polling.
- [x] Tauri commands in `src-tauri/src/cast/commands.rs`, registered in `lib.rs`
      (seam). App commands need no capability entries, as with library transfer.
- [x] Unit tests: message framing encode/decode round trip, oversized frame
      rejection, JSON payload parsing, state mapping to the `NativeAudioState`
      shape. Library-transfer discovery tests still pass.
- [x] Connection stages logged through the `log` crate (see "Not extracted":
      no second trace system).

Implementation notes:

- `cast_connect` takes a device `id`, never an address: the webview can only
  reach devices the running browse found.
- `cast_load` takes the `audioUrl` from `tts_prepare_native_audiobook_playback`
  and accepts it only if it resolves (symlinks included) to a `playback.wav`
  inside the audiobooks folder.
- `cast_get_state` returns `need` once and then clears it; a failed session
  drops its media server there. App reset calls `CastState::stop()`.
- `APP_ID` is still the Default Media Receiver (`CC1AD845`), marked
  `shortcut:` until the Papercut app ID exists.

Evidence:

- 16 cast tests, including a scripted fake Cast device over real TLS that
  checks the whole message sequence (`CONNECT`, `GET_STATUS`, `LAUNCH`,
  transport `CONNECT`, `LOAD`, reader message, `SEEK`, `STOP`) and an
  unreachable device ending in an error after its retries. Full Rust lib suite
  336 passed; Android `aarch64` check clean.
- Owner-network smoke (`PAPERCUT_CAST_QA=controls PAPERCUT_CAST_TEST_WAV=… cargo
  test --lib manual_stage6_qa -- --ignored --nocapture`; was `manual_cast_smoke`) on the Stage 1 Chromecast:
  found in 0.3 s; playing 3.5 s after connect; seek, rate 1.5, pause and stop
  all confirmed by the device's media status.
- Not yet observed: pulling the device's power or Wi-Fi. The code path is the
  heartbeat timeout (15 s) then three reconnects, which the unreachable-device
  test covers; owner to confirm on hardware.

Acceptance criteria:

- Owner smoke on each desktop OS available: devices appear in a debug command
  output within 5 s; a saved audiobook plays on the TV via the commands alone.
- Pulling the device's power or Wi-Fi produces a clean error state, no hang, no
  orphaned media server.
- Library-transfer behavior unchanged (its existing tests pass).

### Stage 4: Receiver Page

- [x] `site/cast/receiver/` page, CSS, and JS as specified above.
- [x] Focused view with cross-fade, RTL support, overscan-safe margins.
- [x] All receiver states (idle, loading, playing, paused, buffering, error,
      ended).
- [x] Window management: request on low window and on seek outside window;
      keep at most 3 windows.
- [x] Message validation (version, session, schema).
- [x] `site/build.mjs` generates `timeline.js` from
      `src/tts/playback/playbackTimeline.ts`; the stale-copy check is
      `site/source/receiverTimeline.test.mjs` (runs in `npm test`, which CI runs
      whenever `src/` changes). `netlify.toml` pins `NODE_VERSION`, sets the
      receiver security headers, and rebuilds when `playbackTimeline.ts`
      changes.
- [x] Browser-fallback message, `noindex`. Google's receiver library is loaded
      only on a Cast device (`CrKey` user agent), not for site visitors.
- [x] Receiver registered: app ID `5F1799E5`, unpublished, owner's Chromecast
      added as a test device. **Release item:** the console URL currently points
      at the PR 117 deploy preview
      (`https://deploy-preview-117--trypapercut.netlify.app/cast/receiver/`); set
      it back to `https://trypapercut.app/cast/receiver/` after merge, before
      publishing.

On-TV evidence (Stage 1 Chromecast, receiver on the deploy preview, read through
the device's remote debugger on port 9222, which registered test devices expose):

- B1/B2 settled: the custom receiver launches and plays the sender's
  `http://<lan-ip>` WAV from the HTTPS page (the device logs a mixed-content
  warning and plays it anyway).
- Two receiver bugs found and fixed: the CSP blocked Shaka Player, which the
  framework loads from `ajax.googleapis.com`; and the page lacked
  `<cast-media-player>`, so every `LOAD` failed.
- Text lag after a chunk boundary: median 105 ms (39–190 ms, 13 boundaries),
  measured including the probe's own sampling, after switching to
  swap-then-fade and a 50 ms clock. Was 295 ms with fade-out-then-swap.
- With the background wave (Chromecast 3rd gen, Chrome 90, 1280x720 CSS px at
  1.5x): still wave median 75 ms (32–161 ms, 12 boundaries); drifting wave
  median 141 ms (69–225 ms, 7 boundaries). Inside the 250 ms target; the
  cast menu's Animate Background switch turns the drift off.
- Continuous left-to-right scroll (seamless tile, 90 s linear loop, ~16 px/s):
  median 92 ms (2–249 ms, 10 boundaries).
- Frame rate (requestAnimationFrame over 10–15 s): this device tops out near
  30 fps (still wave: 28–29 fps, 33 ms frames). Scrolling every frame with a
  separate full-screen fade layer fell to 12–16 fps with 113–154 late frames
  per run and 1–2 s stalls. Shipped instead: the fade baked into the wave tile
  (no extra layer) and the scroll stepped 10 times a second: 28 fps, 33 ms
  frames, 10–13 late frames, same as still. Text lag with it: median 86 ms
  (4–318 ms, 13 boundaries; the 318 ms one likely the smoke test's seek).
- Wave sharpness: the layer draws at ~2230 device px, so the wave is baked at
  2560 px lossless; a 1920 px lossy bake looked soft up close.
- Seek far ahead (40 s → 500 s): the receiver sent `need` with `atSec`, the
  sender answered with the window from chunk 87, and the right text showed in
  about 0.2 s.
- Smoke: `PAPERCUT_CAST_TEST_WAV=… PAPERCUT_CAST_TEST_CHUNKS=… cargo test --lib
  manual_receiver_smoke -- --ignored --nocapture`.
- Note: connecting to a device that already runs the receiver reuses that page,
  so after a receiver deploy, stop the app on the TV once to load the new
  version.
- Owner check passed (2026-12-08): legibility from across the room in English
  and Arabic.

Pre-registration evidence: fallback page renders with no console errors; the
TV layout (paused state, Arabic current chunk, English neighbours) checked by
filling the DOM at 1280×720; `timeline.js` imports and maps time in the
staleness test. Not yet run on a TV: the receiver's Cast framework wiring, the
CSP against what the framework loads (check the device's console via
`chrome://inspect` if anything is blocked), HTTPS-page-plays-HTTP-media (B2).

Acceptance criteria:

- Owner reviews on a real TV: English and Arabic audiobooks render legibly from
  across a room; current chunk changes in step with audio; seeking far ahead
  shows the right text within 1 s.
- Malformed or foreign messages are ignored without visible errors.
- Security headers present on the deployed receiver (checked with `curl -I`).
- Netlify site build still passes.

### Stage 5: App Integration

- [x] `src/cast/castAudio.ts` adapter with the `nativeMobileAudio.ts` shape
      (shared `RemoteAudio` interface).
- [x] Every seam carries a `// cast:` marker and matches the Code Layout
      And Removal table.
- [x] `castModeRef` branch in `useTtsPlayer`; reuse status polling and
      time-to-chunk mapping.
- [x] Cast button and device picker in AudioControls; hidden on documents
      without playable saved audio unless a Cast session is active; privacy note
      in the picker.
- [x] Stop casting returns control to local playback at the same chunk
      (paused stays paused; a lost device lands paused).
- [x] App reset/erase stops casting first (in Rust, `app_reset.rs`).
- [x] i18n keys in every locale; i18n validation passes.
- [x] Tests: adapter unit tests, `useTtsPlayer` cast-branch tests mirroring the
      native mobile tests, picker tests including keyboard use.
- [x] Owner smoke (below): cast from an imported audiobook bundle to a
      Chromecast 3rd gen with `tauri:dev`, 2026-12-08.

Deviations from the plan:

- Discovery runs only while the picker is open (no background mDNS traffic).
- The cast button sits before Save so Save stays the row's last control.
- The privacy note shows every time in the picker, not only on first cast:
  one less piece of stored state, and the note is one line.
- No desktop mirror of the TV view: the reader highlight already follows the
  TV; a second rendering path is not worth maintaining.

Acceptance criteria:

- Frontend tests, TypeScript, ESLint, i18n validation, and Rust tests pass.
- Owner smoke: start casting from a saved audiobook, pause/resume/seek/rate
  from the desktop, desktop reader highlight follows the TV, stop casting and
  resume locally at the same chunk.
- Existing local desktop playback unchanged (existing tests pass; owner smoke).

### Stage 6: Desktop Hardening And Release

Stage 6 evidence (2026-12-08, Linux desktop, Chromecast 3rd gen, debug build,
`manual_stage6_qa` in `src-tauri/src/cast/commands.rs`):

| Check | Result |
| --- | --- |
| Time to first audio, cold launch | 4.1 s from connect to audio (target < 5 s) |
| Time to first audio, receiver already open | 3.5 s |
| Memory while casting | +5.6 MB over the idle process, flat after 60 s |
| CPU while casting | 0.25% of one core over 60 s |
| 70-minute audiobook | duration read right (4220 s); jump to the end; ends as `ended`, stays connected |
| Another app takes over the TV | session reports "Another app took over the Cast device" and disconnects in ~5 s |
| Two Papercut senders on one TV | Fixed and passing: the first sender now reports "Another app took over the Cast device" (the app pauses locally); the second plays. Our media session is the one whose `MEDIA_STATUS` echoes our `LOAD`'s `requestId`; a higher id after that is a takeover, a lower one a stale status |
| App quit while casting | Fixed and passing: `CastState::stop` with a 1 s wait on `RunEvent::Exit` sends `STOP` and waits for it (0.1 s); the TV returns to its home screen. Before: it played ~95 s of buffer, then showed "This audiobook could not be played." |
| Legibility, English and Arabic | Owner check passed |

Owner-only rows still open: macOS and Windows, stop from the TV remote, Wi-Fi
drop and recovery, speakers and Nest Hub.

- [ ] QA matrix: each desktop OS × each test device; 1-hour-plus audiobook;
      end of book; Wi-Fi drop and recovery; another app takes over the device;
      stop from the TV remote; app quit while casting; two Papercut senders on
      one network.
- [ ] Google Cast for Audio is enabled: try a Nest/Home speaker (receiver runs
      with no screen; audio must still play) and a Nest Hub. Speaker groups are
      out of scope but appear in the picker; check what connecting to one does
      and hide groups or show a clear error.
- [ ] Before merge, the console's receiver URL stays on the PR's deploy
      preview; switch it to `https://trypapercut.app/cast/receiver/` only after
      the merge deploys there (until then production returns 404).
- [ ] Measure: time from tap to first audio, memory of the media server, CPU
      while casting.
- [ ] Publish the receiver in the Cast console.
- [ ] User docs and release notes; update `docs/kokoro-tts.md` playback section
      to link here.

Acceptance criteria:

- Every QA matrix row passes or has an owner-accepted known issue.
- Time to first audio under 5 s on a normal home network for a saved
  audiobook whose stitched track already exists.
- Receiver published and working on a non-registered device.
- Owner approves release.

### Stage 7: Android Sender

Stage status: Approved 2026-12-09; in progress on `task/cast-android-ios`.
Desktop (Stages 1–6) merged in PR 117.

What already works on Android, unchanged: the Rust Cast client, wire format,
media server and receiver (`cargo check` for `aarch64-linux-android` is clean),
`cast_load`'s audiobook-folder check (Android also stores `playback.wav` under
the audiobooks folder and passes a `file://` URL), and the reader protocol.

What blocks Android today:

| Gap | Where | Why it matters |
| --- | --- | --- |
| No Android browse | `cast/discovery.rs` runs a stub on Android | The picker would never list a TV |
| Cast button hidden | `CastButton.tsx` returns `null` on mobile user agents | No way to start casting |
| Cast mode off on mobile | `useTtsPlayer.ts`: `castModeRef = !nativeMobilePlatform && isCasting()` | Playback would stay on the phone's speaker |
| The process sleeps | No foreground service of ours; Wi-Fi and CPU may sleep with the screen off | Android kills or freezes the media server and heartbeat; the TV stalls |
| The WebView pauses in the background | `castAudio.ts` answers the receiver's `need` from JS polling | With the screen off, nothing sends the next text window; the TV's text stops after ~30 chunks while audio plays on |

#### Proposed design (decisions for the owner)

1. **Discovery: reuse the library-transfer Android NSD bridge, made
   service-agnostic** (the Android half of what Stage 1.5 did for desktop).
   `TransferDiscovery.kt` takes the service type as an argument and stops
   enforcing transfer's 3-field TXT schema in Kotlin; Rust already rejects any
   transfer record that is not exactly that schema (`library_transfer` tests
   keep proving it). TXT bounds become the shared `lan::dns_sd` ones (16
   fields, 1024 bytes). Cast's `discovery.rs` gets an Android `browse` through
   that bridge, which needs the `AppHandle`, so `Discovery::start` takes it.
   Like library transfer: **Android 14 (API 34) or newer**; older phones see
   "Casting isn't available on this device yet." (existing `unsupported` text).
   *Alternative rejected:* a second NSD copy in a cast plugin; two copies of
   fiddly callback lifetime code.

2. **Rust answers the TV's text requests.** When casting starts, the frontend
   hands Rust the whole reader book once: timings and chunk **text**, never
   audio, kept only for the session. Text is small next to its audio: the
   stitched WAV runs about 48 KB per second (24 kHz mono 16-bit), so a 1.3 GB
   audiobook is about 7.5 hours, roughly 70,000 words or 0.4 MB of text (about
   0.8 MB for Arabic in UTF-8). That is one IPC message, sent once per load; a
   chunk count cap still bounds it. The session worker answers each
   `need` itself and resends the current window when the look changes. This
   removes the JS polling dependency, so the TV keeps its text with the
   screen off. Desktop gets the same code path (one path, not two), and
   `castAudio.ts` loses its window bookkeeping. `cast_send` and the `need`
   field in `cast_get_state` go away; the theme/background change becomes a
   `cast_set_look` command.

3. **A `cast` Android plugin** (`src-tauri/plugins/cast/`, Android only, same
   layout as `library-transfer`) running a foreground service while casting:
   - type `mediaPlayback` (the phone is the media source; matches the
     permission the native audio plugin already declares). Play's
     foreground-service declaration needs a short video of casting; F-Droid
     needs nothing extra;
   - holds a partial wake lock and a high-performance Wi-Fi lock for the
     session, so the media server and heartbeat keep running with the screen
     off;
   - notification "Casting to <TV>" with **Stop** (stops the TV and the media
     server through `CastState::stop`) and tap-to-open; `POST_NOTIFICATIONS`
     is already requested by the native audio plugin, and without it the
     service still runs (Android only hides the notification);
   - started from `cast_connect` (the user just tapped, so starting a
     foreground service is allowed) and stopped by every path that ends the
     session (Stop, lost device, app reset, notification Stop).

4. **Local player hands over cleanly.** On Android the cast branch replaces
   the native audio plugin for the session, exactly as on desktop: `speak()`
   already stops the previous output, which ends the native plugin's media
   session and notification, so only the cast notification shows. When
   casting stops, playback returns to the native player paused at the same
   chunk (desktop behaviour). Lock-screen play/pause for the TV is **not** in
   scope: it would mean replacing the native plugin's MediaSession player,
   which we do not own; the cast notification's Stop covers the acceptance
   criterion.

5. **Large audiobooks (1 GB and more).** The audio never passes through
   memory, IPC or the WebView: the media server streams `playback.wav` from
   disk in ranges (`io::copy` of the requested range), and the TV seeks by
   byte offset, so file size only costs disk reads. Limits that do apply:
   - the WAV format caps one track at 4 GiB, about 24.8 hours at this rate;
     stitching already refuses anything bigger (`bundle/wav.rs`), so casting
     inherits that ceiling;
   - preparing the stitched track for a big book takes a while on a phone the
     first time (existing behaviour; the button shows the loading state);
   - phone storage and Wi-Fi throughput (about 0.4 Mbit/s of audio) are the
     real costs, both small for Wi-Fi.
   Desktop tested only a 70-minute book (about 200 MB), so a 1 GB+ book is an
   explicit QA row on both platforms.

6. **iOS stays deferred** (Platform Matrix): suspension kills the media server
   within minutes, and no background mode fits "serve audio to another
   device" without App Store risk. The cast button stays hidden on iOS.

#### Checklist

- [x] Shared NSD bridge: service type argument (allowlist: transfer, cast),
      one plugin slot per service, shared TXT bounds in Kotlin; the Rust NSD
      adapter moved to `lan::dns_sd::Nsd`. Robolectric 12 tests, Rust 339.
- [x] Cast Android browse through the bridge; `Discovery::start(app)`; one
      browse loop for every platform. `cargo check` for Android clean.
- [x] Rust-held reader book: `cast_set_reader` (once per load) and
      `cast_set_look`; the worker answers `need`; `cast_send`, `need` in
      `cast_get_state` and `readerWindow.ts` removed; window tests ported to
      `cast/reader.rs`; the scripted-device test checks a stale-session `need`
      is ignored.
- [x] `src-tauri/plugins/cast/` foreground service, wake and Wi-Fi locks,
      notification with Stop; Robolectric test for start/stop; seam in
      `lib.rs` (plugin registration, `// cast:` marker). The service follows
      the session's worker (`on_closed`), so every end path stops it; the
      notification's Stop ends the session quietly (`ended`, no error); the
      notification text comes translated from the frontend.
- [x] Frontend: show the cast button on Android (hide on iOS); allow cast mode
      on Android in `useTtsPlayer` (phone player → TV → phone at the same
      chunk; iOS stays local); "no devices" hint says "this device", not
      "this computer".
- [x] Docs: Platform Matrix, seams table, removal notes.
- [x] PR 118 review fixes: swiping the app away ends the session through the
      notification-Stop route (`onTaskRemoved`, reported once), since Android
      may keep the process alive; Android browses one adapter, Wi-Fi first
      (the NSD bridge runs one browse per service type); the text window is
      resent after every reconnect (the receiver only asks once it holds
      one); a `LOAD` whose link drops before the TV answers is sent again
      after reconnecting; the keep-alive restarts the service for each new
      session even with the same notice. Declined with reasons on the PR: reserving search
      ids before spawn, waiting for the TV before reporting a start, and
      refreshing the TV position before handing back.
- [ ] Owner QA on an Android 14+ phone (below).

Owner QA:

- [ ] Devices appear in the picker within 5 s; cast starts in under 5 s.
- [ ] Screen off for 60 minutes: audio and TV text keep going.
- [ ] A 1 GB+ audiobook (7+ hours): starts within 5 s once its track is
      prepared, seeks near the end and back within 2 s, TV text right after
      each seek. Repeat on desktop (not covered by Stage 6).
- [ ] Doze (`adb shell dumpsys deviceidle force-idle`) for 10 minutes: still
      casting.
- [ ] App swiped away from recents: the TV stops and the notification goes
      (stopping on swipe is simpler and safer than casting with no app).
- [ ] Notification Stop: TV returns home; app shows casting stopped.
- [ ] Stop in the app: playback returns to the phone paused at the same chunk.
- [ ] Library transfer on the same phone still finds and pairs devices.
- [ ] Play and F-Droid variants both build and pass their checks.

Acceptance criteria:

- Cast continues for at least 60 minutes with the screen off on owner test
  phones, with the TV's text in step.
- Stopping from the notification stops the TV and the media server.
- Play and F-Droid build variants both build and pass their checks.
- Library transfer behaviour unchanged.

### Stage 8: The TV Holds The Book, And iPhone

Design: [Holding A Section](#holding-a-section). Approved 2026-12-09.

- [x] Receiver: hold a section, remember the place
- [x] Rust: encode, serve, offer, top up, reconnect, rejoin
- [x] Frontend: sending/held hints, rejoin on reopening
- [x] iPhone: cast button, Cast discovery and local network text
- [x] Tested on a Chromecast 3rd gen with a local copy of the receiver
- [ ] iOS and Android builds (CI)
- [ ] Owner QA with the published receiver: iPhone, Android, desktop asleep, a book
      over 4 hours, phone left and returned, another TV model

### Stage 9: Evidence-Driven Follow-Ups (Not Scheduled)

Candidates, each needing its own owner decision: official Cast SDKs
for system cast UI, live-synthesis casting, word highlighting on the TV,
iOS 27 lock-screen controls, removing the Android foreground service and (once
phones pass) plain streaming.

## Decision Log

| Date | Decision | By |
| --- | --- | --- |
| 2026-12-08 | Plan drafted: custom receiver, Rust Cast v2 sender, desktop first, Android second, iOS deferred, saved audiobooks only | Claude (proposal) |
| 2026-12-08 | Plan approved; begin Stage 1 on `feature/casting`. Spike parts that need no app ID run first | Product owner |
| 2026-12-08 | Custom receiver app ID `5F1799E5` (unpublished); test device Chromecast 3rd gen | Product owner |
| 2026-12-08 | TV follows the app theme; wave background with Show/Animate switches; wave stepped 10×/s for this device's ~30 fps ceiling | Product owner |
| 2026-12-08 | Google Cast for Audio enabled in the console | Product owner |
| 2026-12-09 | Desktop merged (PR 117). Stage 7 plan approved: shared NSD bridge, Rust answers the TV's text requests, cast foreground service, iOS deferred, 1 GB+ books in QA | Product owner |
| 2026-12-09 | Stage 8 approved: the TV holds the book on every platform, reconnect on return, 20-minute pause limit kept, Quit still stops the TV. Awake screens and silent audio rejected | Product owner |

## References

- Custom Web Receiver: https://developers.google.com/cast/docs/web_receiver/basic
- Build a Custom Web Receiver codelab: https://developers.google.com/cast/codelabs/cast-receiver
- Cast supported media: https://developers.google.com/cast/docs/media
- Cast media messages (64 KB transport limit): https://developers.google.com/cast/docs/media/messages
- Cast registration: https://developers.google.com/cast/docs/registration
- Related Papercut docs: `docs/kokoro-tts.md`, `docs/library-transfer.md`,
  `docs/play-anywhere.md`, `docs/app-reset.md`
