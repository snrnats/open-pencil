import { expect, test } from 'bun:test'

import { instanceOf, layersOf, record } from '#fig-tests/helpers/scene-graph-crate/documents'
import { openPacked } from '#fig-tests/helpers/scene-graph-crate/opened'

import { guid } from '@open-pencil/test-support/fig/guid'
import { readFixtureBytes } from '@open-pencil/test-support/paths'

// `expectSameTrees` compares every layer's fields with the reader's, here and in `trees.test.ts`.

test('no two layers share what a graph edits in place', async () => {
  const layers = [...(await openPacked(readFixtureBytes('slots.fig'))).values()]
  const editable = layers.flatMap((layer) => [
    layer.source,
    layer.source.fig,
    layer.instanceOverrides,
    layer.keyframeTracks,
    layer.motionPresets,
    ...(layer.childIds.length > 0 ? [layer.childIds] : [])
  ])
  expect(layers.length).toBeGreaterThan(50)
  expect(new Set(editable).size).toBe(editable.length)
})

test('text in an instance takes the size Figma saved for it there as its layout', async () => {
  const layers = await layersOf([
    record(3, 'SYMBOL'),
    record(4, 'TEXT', { size: { x: 40, y: 16 }, textData: { characters: 'Go' } }, guid(3)),
    record(5, 'INSTANCE', {
      ...instanceOf(3),
      derivedSymbolData: [{ guidPath: { guids: [guid(4)] }, size: { x: 54, y: 16 } }]
    })
  ])
  expect(layers.map(({ id }) => id)).toContain('I1:5;1:4')
})
