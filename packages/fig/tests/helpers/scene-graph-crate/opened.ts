import { withoutCopiedDefaults } from '#fig-tests/helpers/fig-crate'
import { createFigDocumentSession } from '#fig/document/session'
import { isPlainObject, union } from 'es-toolkit'

import type { GeometryPath, SceneNode } from '@open-pencil/scene-graph'
import { PackedLayerReader } from '@open-pencil/scene-graph/packed'

import { READ_AS_EDITOR } from './bindings'
import { callCrate, difference } from './crate'
import { NOT_CONVERTED, sameField } from './layers'
import { isOutlineField, sameOutline } from './outlines'
import { FROM_TEMPLATE, JOINED_LAYERS, NOT_SHOWN } from './shown'
import { TREE_FIELDS } from './trees'

/** The layers the crate's packed rows make of a file with every page open, by id. */
export async function openPacked(file: Uint8Array): Promise<Map<string, SceneNode>> {
  const reader = new PackedLayerReader()
  const nodes = new Map<string, SceneNode>()
  for (const node of reader.read(await callCrate(file, 'pack_opened'))) {
    if (nodes.has(node.id)) throw new Error(`The crate packs ${node.id} twice`)
    nodes.set(node.id, node)
  }
  reader.recordOverrides((id) => nodes.get(id))
  return nodes
}

/** The graph the reader's session opens a file's pages into. */
export function readerOpened(file: Uint8Array) {
  const session = createFigDocumentSession(new Uint8Array(file).buffer, READ_AS_EDITOR)
  for (const { id } of session.pages) session.loadPage(id)
  return session.graph
}

/**
 * A value without its undefined fields, which the reader writes for what a record leaves out. Maps,
 * bytes, and big integers stay as they are, unlike in JSON.
 */
function defined(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(defined)
  if (!isPlainObject(value)) return value
  return Object.fromEntries(
    Object.entries(value)
      .filter(([, inner]) => inner !== undefined)
      .map(([key, inner]) => [key, defined(inner)])
  )
}

const comparable = (field: string, value: unknown) =>
  field === 'source' ? withoutCopiedDefaults(defined(value)) : defined(value)

const drawSame = (reader: readonly GeometryPath[], packed: readonly GeometryPath[]) =>
  reader.length === packed.length &&
  reader.every(
    ({ windingRule, commandsBlob }, at) =>
      windingRule === packed[at].windingRule && sameOutline(commandsBlob, packed[at].commandsBlob)
  )

function nodeDifferences(reader: SceneNode, packed: SceneNode, generated: boolean): string[] {
  const differences: string[] = []
  for (const field of union(Object.keys(reader), Object.keys(packed)) as Array<keyof SceneNode>) {
    if (field !== 'source' && NOT_CONVERTED.has(field)) continue
    if (NOT_SHOWN.has(field) || JOINED_LAYERS.has(field)) continue
    if (FROM_TEMPLATE[reader.type]?.has(field)) continue
    if (generated && field !== 'type' && !TREE_FIELDS.has(field)) continue
    // Most fields are the same, which this tells much faster than the exceptions below.
    if (Bun.deepEquals(reader[field], packed[field]) && field in reader === field in packed)
      continue
    const same =
      field in reader && field in packed && isOutlineField(field)
        ? drawSame(reader[field], packed[field])
        : sameField(field, comparable(field, reader[field]), comparable(field, packed[field]))
    if (!same || field in reader !== field in packed)
      differences.push(difference(`${reader.id} ${field}`, reader[field], packed[field]))
  }
  return differences
}

/** The layers that draw another, which the crate gives no fields of their own yet. */
const DRAWN_WITH_LAYERS: ReadonlySet<SceneNode['type']> = new Set([
  'STICKY',
  'SHAPE_WITH_TEXT',
  'CONNECTOR'
])

/** Where the layers made from packed rows differ from the reader's, field by field. */
export function openedDifferences(
  graph: ReturnType<typeof readerOpened>,
  packed: ReadonlyMap<string, SceneNode>
): { compared: number; differences: string[] } {
  const differences: string[] = []
  const nodes = [...graph.getAllNodes()].filter(({ id }) => id !== graph.rootId)
  const ids = nodes.map(({ id }) => id)
  const extra = [...packed.keys()].filter((id) => !graph.getNode(id))
  if (extra.length > 0) differences.push(difference('layers', ids, extra))
  for (const node of nodes) {
    const own = packed.get(node.id)
    if (!own) {
      differences.push(`${node.id}: no packed layer`)
      continue
    }
    const parent = node.parentId ? graph.getNode(node.parentId) : undefined
    const generated = parent !== undefined && DRAWN_WITH_LAYERS.has(parent.type)
    const placed = { ...own, parentId: own.parentId ?? graph.rootId }
    // The reader keeps no layout or an empty one for these by how it made them; no save writes it.
    if (generated && !node.source.fig.layout)
      placed.source = { ...own.source, fig: { ...own.source.fig, layout: null } }
    for (const found of nodeDifferences(node, placed, generated)) differences.push(found)
  }
  return { compared: nodes.length, differences }
}
