import { test } from 'bun:test'

import {
  instanceOf,
  INTERNAL_PAGE,
  layersOf,
  record
} from '#fig-tests/helpers/scene-graph-crate/documents'

import type { NodeChange } from '@open-pencil/kiwi/fig/codec'
import { guid } from '@open-pencil/test-support/fig/guid'

// A page brings the components it uses with the frames around them, read without the frames' other
// layers.

const COLLECTION = guid(30)
const [LIGHT, DARK] = [guid(10), guid(11)]
const [SHOWN, LENGTH] = [31, 32]

const variable = (
  id: number,
  dataType: string,
  values: [light: Record<string, unknown>, dark: Record<string, unknown>]
): NodeChange => ({
  guid: guid(id),
  type: 'VARIABLE',
  name: `Variable ${id}`,
  variableResolvedType: dataType,
  variableSetID: { guid: COLLECTION },
  variableDataValues: {
    entries: [LIGHT, DARK].map((modeID, at) => ({
      modeID,
      variableData: { dataType, value: values[at] }
    }))
  }
})

const VARIABLES: NodeChange[] = [
  {
    guid: COLLECTION,
    type: 'VARIABLE_SET',
    variableSetModes: [
      { id: LIGHT, name: 'Light', sortPosition: 'a' },
      { id: DARK, name: 'Dark', sortPosition: 'b' }
    ]
  },
  variable(SHOWN, 'BOOLEAN', [{ boolValue: true }, { boolValue: false }]),
  variable(LENGTH, 'FLOAT', [{ floatValue: 20 }, { floatValue: 40 }])
]

const bound = (variableField: string, id: number, resolvedDataType: string) => ({
  variableConsumptionMap: {
    entries: [
      {
        variableField,
        variableData: {
          dataType: 'ALIAS',
          resolvedDataType,
          value: { alias: { guid: guid(id) } }
        }
      }
    ]
  }
})

const IN_DARK = {
  variableModeBySetMap: {
    entries: [{ variableSetID: { guid: COLLECTION }, variableModeID: DARK }]
  }
}

test.each<[string, Partial<NodeChange>, Partial<NodeChange>]>([
  ['the visibility it binds', { visible: false, ...bound('VISIBLE', SHOWN, 'BOOLEAN') }, {}],
  ['the size it binds', bound('WIDTH', LENGTH, 'FLOAT'), {}],
  ['a number in the mode it sets', { ...IN_DARK, ...bound('STACK_SPACING', LENGTH, 'FLOAT') }, {}],
  ['its mode to a length in the component', IN_DARK, bound('CORNER_RADIUS', LENGTH, 'FLOAT')],
  ['its mode to a layer the component shows', IN_DARK, bound('VISIBLE', SHOWN, 'BOOLEAN')]
])('a frame read for the component in it gives %s', async (_, frame, layer) => {
  await layersOf([
    ...VARIABLES,
    record(5, 'INSTANCE', { ...instanceOf(4), size: { x: 10, y: 10 } }),
    record(3, 'FRAME', { size: { x: 100, y: 100 }, ...frame }, INTERNAL_PAGE),
    record(4, 'SYMBOL', { size: { x: 10, y: 10 } }, guid(3)),
    record(6, 'RECTANGLE', { size: { x: 5, y: 5 }, ...layer }, guid(4))
  ])
})
