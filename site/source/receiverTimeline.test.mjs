// The receiver's timeline.js is committed so the site can be previewed without a
// build; this fails when playbackTimeline.ts changed and the copy was not rebuilt.
import { readFile } from 'node:fs/promises'
import {
  expect,
  test,
} from 'vitest'

import {
  renderReceiverTimeline,
  timelineOutput,
} from './receiverTimeline.mjs'

test('receiver timeline.js matches playbackTimeline.ts (run node site/build.mjs)', async () => {
  expect(await readFile(timelineOutput, 'utf8')).toBe(await renderReceiverTimeline())
})

test('receiver timeline.js runs as plain JavaScript', async () => {
  const { findPlaybackChunk, chunkSeekSeconds } = await import(timelineOutput)
  const timeline = {
    audioDurationSec: 10,
    chunks: [{
      startSec: 0,
      durationSec: 4,
    }, {
      startSec: 4,
      durationSec: 6,
    }],
  }
  expect(findPlaybackChunk(timeline, 5)).toBe(timeline.chunks[1])
  expect(chunkSeekSeconds(timeline.chunks[0], 0.5)).toBe(2)
})
