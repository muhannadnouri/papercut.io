# PR 85 review fixes: owner smoke checklist

Run against the candidate containing all four review-fix stages. Record the build
or commit, OS/device, book, result, and diagnostics for any failure. Record desktop smoke evidence as described below. The remaining checks need
owner observations on the relevant devices.

Start on desktop and Android; repeat on iOS when a build is available. Leave any
untested platform explicit. Use an existing large EPUB/HTML audiobook, a compatible
older imported audiobook bundle, and an embedded-text PDF with saved audio. Include Arabic
or RTL text and an OCR PDF if available. Existing saved audio needs no regeneration
for these fixes; do not edit saved manifests to manufacture fault cases.

## Desktop smoke coverage

For a local Linux build, run `npm run smoke:desktop` from the repository root.
For pre-PR evidence on both platforms, push the candidate commit and dispatch
`desktop-smoke` on that branch. Record the tested SHA, the result for each OS
and the run URL. Credit a passing leg only for its tested build and platform.
Rerun on the new SHA if the candidate changes. [Local prerequisites and reports](desktop-smoke-e2e.md#running-the-reading-journey) · [Branch dispatch and artifact retrieval](desktop-smoke-e2e.md#run-on-a-pushed-branch)

Skip the covered observation when the named case passes on the candidate SHA and OS. DS-001, DS-003, DS-005 and DS-009 use **Paste Text**. DS-004 uses an embedded-text PDF.

| Reader check | What the desktop run verifies | What still needs an owner |
| --- | --- | --- |
| 1. Reopen from Library | DS-001: After saving a bookmark and restarting the app, the saved passage is in the viewport and the restoration notice’s Top control works. | Use the large book to check the loading status, a flash of the beginning, a second jump and the number of notices. |
| 2. Rapid reopen and late-page PDF restore | DS-004: Reopen the embedded-text PDF from Library after restart and verify the saved page and passage are visible. DS-005: Reopen the same pasted-text book twice within 20 seconds in one process, verify the saved passage and use Top. DS-009: Leave a late search result without bookmarking, reopen from Library and verify the first entry and usable Back control. | Check rapid reopen and unbookmarked opening for other formats. |
| 3. Open a search result | DS-001: Opening the named Keyword result brings its off-screen target into the viewport. The journey then bookmarks that target. DS-003: With A already bookmarked, open search result B, increase the font size and use **Jump to Bookmark**. A returns to view at the larger size. | Change font family, repeat after another search and clear the search mark. Check the large-book and other-format paths separately. |

Keep remaining format-specific, playback, accessibility,
installation and device checks on their listed platforms. If a smoke leg fails,
open its command log and read the step and exception in `failure.txt` when
available. For UI failures, inspect the screenshot and visible-text capture
alongside the exception. For setup failures, inspect the failed Actions step.

## Reader restoration and search

1. Save a bookmark well into a large book, close it, and reopen from Library.
   Expect the restoring status, then the saved passage without a second jump or
   a flash of the beginning. Confirm a single restoration notice and usable controls.
2. For rapid reopen outside DS-005 coverage, close and reopen the same book again within 20 seconds. Its restore must finish
   normally without an earlier open's timer revealing it prematurely. Use DS-009 for the pasted-text unbookmarked path on passing desktop builds. For remaining builds and formats, open a book without a bookmark. Manually restore a late-page PDF bookmark on platforms or builds without a passing DS-004.
3. Follow the [desktop smoke coverage table](#desktop-smoke-coverage) for the portions covered by a passing DS-001 or DS-003. Open a search result away from the bookmark. Confirm the result opens at its
   target; Return to bookmark restores the saved passage. Repeat after changing
   reader font/size and after another search, including clearing the search mark.
   No stuck restoration status or jump to an unrelated passage should occur.

## Playback targets and later commands

A passing DS-006 on the candidate SHA and OS covers selecting the final passage in the saved HTML fixture, starting the correct chunk, advancing playback and highlighting that passage. For item 1, keep the audible checks, early and middle targets, viewport action, older user bundles, PDF/OCR and other unavailable targets. A passing DS-014 covers a valid saved HTML book with an unnarrated selection, its visible unavailable message, idle player and explicit recovery from the beginning. [DS-006 evidence](desktop-smoke-e2e.md#11-play-a-saved-audiobook-from-a-selection)

On the tested build and OS, DS-008 covers the ordinary jump back to the current chunk boundary in item 2. DS-010 covers Stop followed by Play from beginning in the same book in item 3. DS-007 covers holding and resuming the player position after a proportional start in item 4. Continue the other-book, skip, audible, mobile and background checks. [Cases and rehearsal evidence](desktop-smoke-e2e.md#12-playback-commands-and-opening-an-unbookmarked-book)

1. In the existing large book and an imported older bundle, use Play from here at
   early, middle, and late passages. Repeat from a text selection. Listen for the
   intended passage and confirm highlighting follows it. HTML in-chunk timing is
   approximate; PDF/OCR starts at the resolved chunk boundary. A requested passage
   that cannot be verified must show an unavailable result rather than play from
   the beginning or an unrelated passage.
2. Repeat while already playing. Then issue an ordinary jump to that same chunk;
   it should use the chunk boundary rather than inherit the earlier in-chunk offset.
   Check Backward, Forward, and a jump to another chunk as well.
3. Start Play from here and quickly Stop, then start from the beginning or another
   book. The new playback must not inherit the canceled offset or play old audio.
   Repeat rapid interactions where the controls allow them; exact pending-command
   races are also covered by automated regressions.
4. After sound begins from a proportional start, Pause and Resume. It must continue
   at the paused position. On mobile, background/lock for 20–30 seconds, return,
   and try Pause/Resume and skip. Stop must prevent later ghost playback.

## External imports and visible errors

A passing DS-011 covers two distinct bundle paths forwarded together to the running desktop executable, one Library entry for each, and reopening both. Retain file-manager associations, cold launch, mixed EPUB/bundle delivery and the busy-operation check.

1. From the OS file manager, open a valid `.papercut-audiobook` with Papercut both
   closed and already running. Where OS multi-open is available, open an EPUB and
   two distinct bundles together. Also open another bundle while an import or
   audiobook operation is busy. On a disposable profile, also deliver an EPUB
   and a companion bundle while a Library move or title edit is pending. Verify
   that both items wait, import once after the write settles, and leave the
   Library ready for another request. Repeat with a move confirmation already
   open and verify that it stays open with the original selection. The frontend
   regression controls these overlaps with mocked native calls. Keep this
   check for the OS handoff and provider access.
2. **Covered by DS-002 on Linux and Windows.** When the case passes on the candidate
   build and OS, record its run URL and skip this manual check there. On other
   platforms or builds without a passing result, make a disposable plain-text file with a `.papercut-audiobook` extension. Open
   it while Library is active and again with a reader open. Expect one visible,
   dismissible error on the current surface without forced navigation. A valid
   import must still work afterward. Keep existing valid bundles unchanged.
3. On iOS, alternate valid and invalid bundle imports from local Files and a cloud
   provider for several cycles, then open a normal document. Expect no access
   errors or stuck import. This smoke check can reveal provider failures; it does
   not prove balanced security-scope accounting by itself.

### PR 124 device regression evidence (2026-12-18)

Android: Pixel 10 Pro, PR 124 CI build at `22bdfa95`, signed with the existing
developer key and installed in place. Used synthetic PDFs and the repository's
Harbor Signals audiobook fixture.

| Check | Observation |
| --- | --- |
| Native file picker cancellation | Library displayed Import Cancelled and could reopen the picker. |
| PDF import and cancellation | A 180-page text PDF imported. Cancelling a separate 1,800-page PDF displayed Import Stopped (0 added, 0 failed); the next scanned PDF imported successfully. |
| Android Files handoff | Open with Papercut on the imported PDF identified the duplicate once. Open with Papercut on Harbor Signals imported the audiobook and opened its reader. Dismissing the Android Open With chooser returned to Files. Delivering an invalid bundle displayed a dismissible invalid or unsupported bundle error and retained the existing audiobook. |
| Interrupted OCR | Force-stopping Papercut during recognition retained the PDF and showed an interrupted recognition notice after launch. Resume continued from page 2 and reached page 7. |
| OCR cancellation | The candidate twice stayed on Stopping text recognition. Tesseract terminates its worker without settling pending job promises. The fix now aborts the page wait; regression tests and an isolated Linux WebView run verified cancellation, retry and cancellation again. Recheck on Android with the fixed APK. |
| Physical Cast | Linux and Android discovered and connected to the same Chromecast. Android entered playback, reconnected, and returned to the local controls after Stop; local playback requested notification permission. A temporary Android Wi-Fi interruption produced a visible lost-connection notice and paused playback; Try Again reconnected after Wi-Fi was restored. Desktop remained at Loading on three attempts. Android could not reach either the desktop's Cast media port or an independent temporary TCP test listener on the same address. Resolve LAN reachability before diagnosing the desktop load as an application regression. |
| Cast control eligibility | Linux WebView DS-015 passed with Cast hidden on a document without playable saved audio, visible on Harbor Signals, and the device picker preference persisted after restart. Component regressions cover changing eligibility while a picker is open and keeping an active Cast session controllable. |

Remaining owner checks: confirm the fixed Android OCR cancellation settles and
the same document can resume or complete without restarting; repeat installed
file handoffs while busy and with an open reader; verify actual receiver playback
position and audible output, mid-track Cast handoff, receiver power loss and the
connection deadline. Repeat the corresponding provider and lifecycle cases on
iOS. The fixture's silent audio cannot demonstrate audible output.

### Integration with PR 125 (2026-12-21)

Merged main at `dbb418d8`, using its shared Tesseract/Myna recognition engine,
staged page storage and extracted reader/Library hooks. Kept PR 124's import
phase ownership, inventory read ordering, bulk search invalidation and delayed
interrupted-recognition notice. Recovery preserves the saved engine and rejects
an attempt whose recognition generation has been superseded.

The earlier physical-device observations above apply to the pre-merge candidate.
On the integrated Android build, test Cancel during Tesseract and Myna page
recognition (where the model is installed), retry without restarting, and verify
that cancellation retains previously committed text. Explicit cancellation now
discards the current attempt's staged pages. Force-close and resume a separate
interrupted attempt to verify staged recovery, engine selection and unchanged
committed text. Also check a newly recognized PDF reading copy and an existing
saved PDF audiobook whose recognition generation changes.

Integrated local verification: 1,302 frontend tests passed (1 skipped), 712
default-feature Rust tests passed (10 ignored), and 815 Rust tests passed with
native TTS and experimental search embeddings enabled (19 ignored). Production
frontend and native Linux builds succeeded. Isolated Linux WebView cases DS-002,
DS-004, DS-015 and Tesseract cancel/retry/cancel passed with the merged code.

## Keyboard and screen reader

Use the keyboard to open a book, invoke passage playback/Return, and dismiss an
import error. Confirm usable focus, a single status/error announcement, and no
interaction with the hidden book before restoration finishes. Repeat narrow or
large-text layouts used on the target devices.

## Erase all data

Recorded results are under Acceptance in [app-reset.md](app-reset.md). Use a built bundle,
because `tauri dev` can't relaunch, and
disposable data only. Desktop dev and release builds share one profile, so on Linux set
`XDG_DATA_HOME` and `XDG_CACHE_HOME` to temporary folders. Run on Linux, Windows and
macOS, then Android and iOS. Record untested platforms explicitly.

1. Import a PDF with recognized text, an EPUB and a folder. Add a bookmark, save an
   audiobook, install a voice and change the theme. Open Settings > Library & Data > Review Data to
   Erase. Expect a spinner and message until the summary loads.
   Expect correct counts and total size, and a disabled **Erase Everything** button. On
   desktop, expect both folder paths to be correct, selectable and left to right. On
   mobile, expect no paths.
2. Tick the acknowledgement, then choose **Cancel**. Expect Settings to return and
   nothing to change.
3. Start an import, then open the dialog. Repeat with audiobook generation, a voice
   download, semantic indexing and a library transfer. Expect the button to stay disabled
   with a message naming the job.
4. Choose **Transfer Library**, then Back. Expect the erase view again, with the
   transfer note visible.
5. Confirm the erase. Expect a restart on desktop and a reload on mobile, then a one-time
   notice and the starting state: starter documents only, default theme and language, no
   bookmarks, no audiobooks, no installed voices.
6. Open the app-data and cache folders. Expect the listed stores gone and the WebView
   profile intact.
7. Re-import the same file. Expect no stale bookmark. Re-download a voice. Expect audio to
   work.
8. Launch with a file argument (Open With), then erase. Expect the file not to reappear
   after the restart.
9. Keep a file in app data open from another program on Windows, then erase. Expect the
   notice to list the path and later launches not to erase anything further.
10. On AppImage, expect the restart to relaunch the AppImage. On Android and iOS, erase
    during audio playback and expect playback to stop. Then start a job so the erase is
    refused while audio plays, and expect playback to continue.
11. Use the dialog with a keyboard and a screen reader, and in Arabic. Expect focus to
    start away from the destructive button, Escape to be ignored while erasing, and a
    correct right-to-left layout.

## Automated fault coverage and remaining acceptance

Mixed missing/invalid spans, skipped canonical mappings, recovery ordering,
forced synchronous/asynchronous restoration failures, canceled API replacement,
fallback search DOM mutations, exact queue/command races, and sub-50 ms clip
clamping have automated regressions. They do not require damaged user books or
hand-edited metadata for this smoke pass.

Record failures with reproduction steps and exported diagnostics before further
changes. This checklist closes the review-fix smoke pass only; broader performance,
platform, accessibility, and release gates in [play-anywhere.md](play-anywhere.md)
remain subject to their own acceptance evidence.

## Settings layout

Check Settings with large text, landscape, RTL, and TalkBack on Android; verify
destination names, focus, scrolling, and touch targets. On desktop, check Zoom and
Reset alignment. Verify search consent/status, transfer Back, and erase Cancel.
Local browser checks used mocked native calls; installed-device acceptance remains
pending.

## Browsing wave zoom

The wide, compact, and portrait browsing layouts use static SVG masks. The
maintainer reported good pinch-zoom results.

1. On the affected device, compare the SVG with the PNG from the preceding
   build at the same window width and theme. Check portrait, compact, and wide
   layouts with open space below the Library panel.
2. Compare the dot edges while pinching and after releasing. Scroll and repeat
   the pinch to check for stutter. Record the device, WebView, zoom level, and
   any visible change.
3. Confirm the wave stays behind Search text and clears when a document opens.
   Check that forced-colors mode hides both the wave and the corner dots.

Chromium verifies layout and simulated zoom. Native rendering cost has not been
profiled.

## npm audit policy

CI prints the full npm audit report, including development dependencies.
High and critical findings block CI. Lower severities remain visible.

### Temporary WebdriverIO exception

Until **January 6, 2027 at 04:15 UTC**, CI warns on
[GHSA-42h4-gpjh-8xhf](https://github.com/advisories/GHSA-42h4-gpjh-8xhf) and
[GHSA-67qx-9g9r-35qr](https://github.com/advisories/GHSA-67qx-9g9r-35qr)
in the development-only copy of `domutils` 3.2.2 used by WebdriverIO.
The exception covers inherited high findings only if all their high causes
trace to these advisories through the expected Cheerio dependencies. Other
high findings and all critical findings still fail CI. At the cutoff, the
same findings fail automatically.

The desktop smoke tests do not call WebdriverIO's `getHTML()` directly.
Forcing domutils 4 breaks selectors in the published Cheerio dependency tree.
Track [Cheerio](https://github.com/cheeriojs/cheerio/issues/5852) and
[cheerio-select](https://github.com/cheeriojs/cheerio-select/issues/1305)
for compatible releases. Refresh the lockfile and verify `npm ci` and
`npm audit --audit-level=high` before restoring that direct audit command
in CI. Remove `scripts/checks/check-npm-audit.mjs`, its self-test, and
this subsection together.

### Retired picomatch exception

GitHub withdrew [GHSA-fc5q-39xc-vjpf](https://github.com/advisories/GHSA-fc5q-39xc-vjpf)
on November 18, 2026. The temporary exception for the transitive development
copy of `picomatch` 4.0.7 expired on December 1, 2026 at 00:00 UTC and is retired.
The [December 3 scheduled CI audit](https://github.com/muhannadnouri/papercut.io/actions/runs/47097768824/job/144223272444)
reported zero high or critical findings and four moderate findings, with no
picomatch finding. This is not a patched-package or vulnerability-free claim.
