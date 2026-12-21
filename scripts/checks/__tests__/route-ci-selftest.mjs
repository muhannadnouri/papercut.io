import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { closeSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const script = fileURLToPath(new URL('../route-ci.sh', import.meta.url))
const jobs = [
  'android_packaging',
  'code_checks',
  'desktop_packaging',
  'desktop_smoke',
  'ios_packaging',
  'pdf_projector',
  'silma_runtime',
]

// Feed the same NUL-delimited paths and read the same output file as Actions.
function route(t, { paths = [], event = 'pull_request', scope = '' }) {
  const dir = mkdtempSync(join(tmpdir(), 'papercut-ci-routing-'))
  t.after(() => rmSync(dir, { force: true, recursive: true }))
  const input = join(dir, 'paths')
  const output = join(dir, 'output')
  writeFileSync(input, paths.length ? paths.join('\0') + '\0' : '')
  const stdin = openSync(input, 'r')
  try {
    const result = spawnSync('bash', [script], {
      env: { ...process.env, EVENT_NAME: event, VALIDATION_SCOPE: scope, GITHUB_OUTPUT: output },
      stdio: [stdin, 'pipe', 'pipe'],
      timeout: 5000,
      encoding: 'utf8',
    })
    assert.ifError(result.error)
    return { result, readOutputs: () => readFileSync(output, 'utf8') }
  } finally {
    closeSync(stdin)
  }
}

const prCases = [
  ['PDF projector', ['experiments/myna-ocr/benchmark/projector/main.rs'], ['code_checks', 'pdf_projector']],
  ['PDF projection input', ['src-tauri/src/document_uploads/pdf/page_text.rs'], ['android_packaging', 'code_checks', 'desktop_packaging', 'desktop_smoke', 'ios_packaging', 'pdf_projector']],
  ['no changed paths', [], []],
  ['docs and site', ['docs/offline-translation.md', 'site/index.html'], []],
  ['desktop helpers', ['scripts/lib/macos/sherpa.js'], ['code_checks', 'desktop_packaging', 'desktop_smoke']],
  ['Windows manifest', ['src-tauri/windows-app-manifest.xml'], ['code_checks', 'desktop_packaging']],
  ['Android helpers', ['scripts/lib/android/constants.js'], ['android_packaging', 'code_checks']],
  ['Android CI setup', ['.github/actions/setup-android-build/action.yml'], ['android_packaging', 'code_checks']],
  ['F-Droid source build', ['scripts/fdroid/source-build.js'], ['android_packaging', 'code_checks']],
  ['iOS helpers', ['scripts/lib/ios/constants.js'], ['code_checks', 'ios_packaging']],
  ['iOS CI setup', ['.github/actions/setup-ios-build/action.yml'], ['code_checks', 'ios_packaging']],
  ['iOS icons with whitespace', ['src-tauri/icons/ios/Icon spécial\n2.png'], ['code_checks', 'ios_packaging']],
  ['shared helpers', ['scripts/lib/paths.js'], ['android_packaging', 'code_checks', 'desktop_packaging', 'ios_packaging']],
  ['shared Rust source', ['src-tauri/src/translation/mod.rs'], ['android_packaging', 'code_checks', 'desktop_packaging', 'desktop_smoke', 'ios_packaging']],
  ['paths on both sides of a move', ['scripts/lib/android/old.js', 'scripts/lib/desktop/new.js'], ['android_packaging', 'code_checks', 'desktop_packaging', 'desktop_smoke']],
  ['mobile inference checker', ['scripts/checks/check-mobile-provider-inference.mjs'], ['android_packaging', 'code_checks', 'ios_packaging']],
  ['SILMA', ['sidecars/silma/Cargo.toml'], ['code_checks', 'silma_runtime']],
  ['candidate-only CUDA config', ['src-tauri/tauri.cuda.conf.json', '.github/workflows/windows-cuda.yml'], ['code_checks']],
]

for (const [name, paths, expected] of prCases) {
  test(`PR routing for ${name}`, (t) => {
    assertRouting(t, { paths }, expected)
  })
}

const dispatchCases = [
  ['cheap', ['code_checks']],
  ['desktop', ['code_checks', 'desktop_packaging']],
  ['desktop-smoke', ['desktop_smoke']],
  ['full', ['android_packaging', 'code_checks', 'desktop_packaging', 'ios_packaging', 'pdf_projector', 'silma_runtime']],
  ['mobile', ['android_packaging', 'code_checks', 'ios_packaging']],
  ['silma-runtime', ['code_checks', 'silma_runtime']],
]

for (const [scope, expected] of dispatchCases) {
  test(`manual routing for ${scope}`, (t) => {
    assertRouting(t, { event: 'workflow_dispatch', scope }, expected)
  })
}

test('scheduled runs use code checks only', (t) => {
  assertRouting(t, { event: 'schedule' }, ['code_checks'])
})

test('unknown manual scopes fail instead of skipping jobs', (t) => {
  const { result } = route(t, { event: 'workflow_dispatch', scope: 'typo' })
  assert.equal(result.status, 1)
  assert.match(result.stderr, /Unsupported validation_scope: typo/)
})

function assertRouting(t, input, expected) {
  const { result, readOutputs } = route(t, input)
  assert.equal(result.status, 0, result.stderr)
  assert.deepEqual(readOutputs().trim().split('\n').sort(),
    jobs.map((job) => `${job}=${expected.includes(job)}`))
}
