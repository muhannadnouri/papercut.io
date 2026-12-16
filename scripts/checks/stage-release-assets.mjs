import { copyFileSync, mkdirSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const [downloads, destination] = process.argv.slice(2)
const assets = new Map()

// GitHub Release assets share a flat filename namespace. Check the entire set before copying.
for (const entry of readdirSync(downloads, { recursive: true, withFileTypes: true })) {
  if (entry.isDirectory()) continue
  const file = join(entry.parentPath, entry.name)
  if (!entry.isFile()) throw new Error(`Expected a regular release asset: ${file}`)
  if (entry.name === 'SHA256SUMS.txt') throw new Error(`Reserved release filename: ${file}`)
  const previous = assets.get(entry.name)
  if (previous) throw new Error(`Duplicate release filename ${entry.name}: ${previous} and ${file}`)
  assets.set(entry.name, file)
}
if (assets.size === 0) throw new Error('No release assets downloaded')

mkdirSync(destination)
for (const [name, file] of assets) copyFileSync(file, join(destination, name))
