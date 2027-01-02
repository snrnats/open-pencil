import type { SceneNode } from '@open-pencil/scene-graph'
import { PackedLayerReader } from '@open-pencil/scene-graph/packed'
import { toError } from '@open-pencil/std/errors'

import type { Opening, Piece, Report } from './types'

/** Opens a page in a worker, making an editor's layers of its packed ones here as they arrive. */
function open(opening: Opening): Promise<Report> {
  return new Promise((resolve, reject) => {
    const worker = new Worker('/worker.js')
    const reader = new PackedLayerReader()
    const nodes = new Map<string, SceneNode>()
    let reading = 0
    let longest = 0
    const started = performance.now()
    worker.onmessage = ({ data }: MessageEvent<Piece | Report>) => {
      if ('piece' in data) {
        const start = performance.now()
        try {
          for (const node of reader.read(data.piece)) nodes.set(node.id, node)
        } catch (error) {
          worker.terminate()
          reject(toError(error))
          return
        }
        const time = performance.now() - start
        reading += time
        longest = Math.max(longest, time)
        return
      }
      const overridesFrom = performance.now()
      reader.recordOverrides((id) => nodes.get(id))
      const overrides = performance.now() - overridesFrom
      const count = (name: string, value: number) => ({ name, value, live: 0, peak: 0, heap: 0 })
      resolve({
        ...data,
        steps: [
          ...data.steps,
          count('main thread: layers', reading),
          count('main thread: longest piece', longest),
          count('main thread: overrides', overrides),
          count('main thread: layers made', nodes.size),
          count('all, with the handoff', performance.now() - started)
        ]
      })
    }
    worker.onerror = (event) => reject(new Error(event.message))
    // A worker takes no target origin, unlike a window.
    // oxlint-disable-next-line unicorn/require-post-message-target-origin
    worker.postMessage(opening)
  })
}

Object.assign(globalThis, { openPage: open })
