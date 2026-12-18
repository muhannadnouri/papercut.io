import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const script = fileURLToPath(new URL('../stage-release-assets.mjs', import.meta.url))

for (const duplicate of [false, true]) {
  test(duplicate ? 'rejects duplicate release filenames before staging' : 'stages regular and CUDA installers together', t => {
    const root = mkdtempSync(join(tmpdir(), 'papercut-release-assets-'))
    t.after(() => rmSync(root, { recursive: true, force: true }))
    const downloads = join(root, 'downloads')
    const stage = join(root, 'stage')
    const regular = 'Papercut_1.11.3_x64-setup.exe'
    const cuda = duplicate ? regular : 'Papercut-CUDA_1.11.3_x64-setup.exe'
    for (const [artifact, name, content] of [
      ['windows', regular, 'regular installer'],
      ['windows-cuda/nsis', cuda, 'CUDA installer'],
    ]) {
      const path = join(downloads, artifact, name)
      mkdirSync(dirname(path), { recursive: true })
      writeFileSync(path, content)
    }
    const result = spawnSync(process.execPath, [script, downloads, stage], { encoding: 'utf8' })
    assert.ifError(result.error)
    if (duplicate) {
      assert.equal(result.status, 1)
      assert.ok(result.stderr.includes(`Duplicate release filename ${regular}`))
      assert.equal(existsSync(stage), false)
    } else {
      assert.equal(result.status, 0, result.stderr)
      assert.equal(readFileSync(join(stage, regular), 'utf8'), 'regular installer')
      assert.equal(readFileSync(join(stage, cuda), 'utf8'), 'CUDA installer')
    }
  })
}
