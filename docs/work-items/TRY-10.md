# TRY-10 — Switching Semantic Search Models After Download

| Field | Value |
| --- | --- |
| Reported | 2026-12-31 |
| Source | Linear TRY-10, “(UI Bug) ModelPicker: Semantic Search Model Switcher Not Working in UI” |
| Classification | Bug, urgent at intake, Semantic Search settings |
| Team | TrypapercutApp |
| Baseline | `241f42312e8c5f3924b2d15f0eb331b0ac55777b` with search embeddings enabled |

## Original Report

After downloading another model, the user could still see the previous model
selected and could not choose the new one. The investigation used this example.

1. Enable Semantic Search with Small FP32 and wait for it to load.
2. In **Manage Models**, download Base FP32.
3. Return to **Search Settings** and try to select Base.

**Expected** — Small keeps running during the download. The user can then
choose Base and confirm the change.

**Observed** — The selector stayed locked while Small was enabled or loaded.
The user had to discover that turning off Semantic Search unlocked selection.

## Findings and Scope

The download screen kept a local choice for file operations. Downloading Base
correctly left the saved preference and the resident Small model alone.
The search controller rejected changes while enabled or busy, and the native
provider refused to replace a resident model. The missing step was a visible
way to request a change from the picker.

Keep one resident model, explicit consent, file integrity checks and protection
against concurrent or stale operations. Preserve the existing off switch.
Changing the selection must never enable search or start an index build.

## Decisions

- **Search Settings** owns the only picker. **Manage Models** lists files.
  **Options** with a chevron reveals file actions such as **Verify Files** and
  **Remove**. A second selection button there would make it unclear which
  screen controls the active model.
- Choosing a downloaded replacement while enabled or loaded opens the
  **Change Search Model?** dialog. **Turn Off and Change** uses the switch's existing
  `setEnabled(false)` path. Configuration catches errors, so a resolved promise
  alone cannot prove the model unloaded. Wait for confirmed native cleanup and
  a fresh check that the target files still exist before saving the choice.
- A failed change keeps the previous model choice. If unloading already
  succeeded, search can remain off. Return focus to the requested row or a
  recovery control unless the user moved focus elsewhere.

## Acceptance Criteria

- [x] Downloading Base leaves Small selected and active. Returning from the
  download focuses Base. Cancelling the change leaves Small active.
- [x] Confirming twice issues one disable. The picker and switch stay locked
  through cleanup and the final cache check.
- [x] Failed disable, failed storage writes, missing files, stale results and
  leaving settings during validation cannot commit the pending choice.
- [x] A failed switch restores focus to the row or **Retry** without taking
  focus back from a control the user chose while waiting.
- [x] Once Base is saved, search stays off until explicitly enabled. Small's
  incompatible index does not count as ready. Rebuilding requires user action.
- [ ] Repeat the switch with real models and disposable app data. Verify the
  saved selection and consent after restart.
- [ ] Check the picker, confirmation and return navigation on a physical
  Android device.

## Verification and References

The implementation in [PR #133](https://github.com/muhannadnouri/papercut.io/pull/133)
introduced the picker and file list in `9ce9d12d`. Commit `d3a12aab` added
failure focus recovery and clarified how to recover incomplete files.

The frontend suite recorded 1,339 passes and one skip for the UI in
`2c7c346a`. The checked outcomes use simulated native operations, per-model caches and
delayed responses. They do not establish real inference or device behavior.

- [Settings integration tests](../../src/components/AppSettings/SearchModelSetup.integration.test.tsx)
  cover the switch sequence, focus, interrupted work and incompatible coverage.
- [Picker tests](../../src/components/AppSettings/SearchModelSetup.test.tsx) and
  [controller tests](../../src/search-semantic/useSemanticSearch.test.ts)
  cover selection controls, consent, busy states and stale completions.
- For manual checks, use the [search lifecycle guide](../user-document-search.md)
  and cases M04 and M05 in the [validation checklist](../search-validation.md)
  at the implementation revision. Use disposable app data and a test library.
