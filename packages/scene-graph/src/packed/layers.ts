import { transformGeometryBlob } from '../copy'
import { instanceLayerId, parseOverridePathKey } from '../instances/layer-ids'
import {
  createInstanceOverrideState,
  missingComponentSwap,
  type InstanceOverrideField
} from '../instances/overrides'
import { layerOverrideValue } from '../instances/overrides/values'
import { sharedDefaultFields, sharedList } from '../node-defaults'
import type { GeometryPath, NodeType, SceneNode, SourceMetadata } from '../types'
import { PackedReader, type PackedRow } from './reader'

/** An outline as the crate packs it (`packages/scene-graph/crate/src/convert/outline.rs`). */
interface PackedOutline extends GeometryPath {
  /** What takes the saved coordinates to the layer's, as the six numbers of a canvas transform. */
  transform?: [number, number, number, number, number, number]
}

/** The fields an instance changes, by the path of the layer they are on, its own under `''`. */
type OverriddenFields = Readonly<Record<string, readonly string[]>>

/** A row of `packages/scene-graph/crate/src/tree/opened.rs` over its type's defaults. */
type PackedLayer = Omit<SceneNode, 'fillGeometry' | 'strokeGeometry' | 'instanceOverrides'> & {
  fillGeometry: PackedOutline[]
  strokeGeometry: PackedOutline[]
  instanceOverrides: OverriddenFields
  source: Omit<SourceMetadata, 'editedFields'>
}

/** A template's row with every other field at its default, so each layer starts with all of them. */
function withDefaults({ nodeType, ...template }: PackedRow): PackedRow {
  const type = nodeType as NodeType
  return { ...sharedDefaultFields(type), ...template, type }
}

/** A field as the crate names it: a swap to a component the file lacks says which. */
const MISSING_SWAP = /^componentId (\d+):(\d+)$/

/**
 * Turns the layers the Rust crate packs into a graph's own. Layers share the lists and records
 * they repeat, as those of a graph may: they are replaced, never edited in place.
 */
export class PackedLayerReader {
  private readonly reader = new PackedReader<PackedLayer>(withDefaults)
  private readonly outlines = new Map<PackedOutline[], GeometryPath[]>()
  private readonly overridden: Array<{ node: SceneNode; fields: OverriddenFields }> = []

  /** The layers of the next piece. A page's parent is null, since the crate knows no root. */
  read(piece: Uint8Array<ArrayBuffer>): SceneNode[] {
    return this.reader.read(piece).map((row) => this.layer(row))
  }

  /**
   * Records the value of every field an instance changes, which is the one the layer shows. Once
   * every piece is read, since an instance comes before the layers in it.
   */
  recordOverrides(layerOf: (id: string) => SceneNode | undefined): void {
    for (const { node, fields } of this.overridden) {
      for (const [path, names] of Object.entries(fields)) {
        const layer = path ? layerOf(instanceLayerId(node.id, parseOverridePathKey(path))) : node
        const recorded = new Map(names.map((name) => overrideEntry(name, layer)))
        if (path) node.instanceOverrides.layers.set(path, recorded)
        else node.instanceOverrides.self = recorded
      }
    }
    this.overridden.length = 0
  }

  private layer(row: PackedLayer): SceneNode {
    const { instanceOverrides: fields, source } = row
    // The row is the layer's own; these of its fields a graph or a file's reader edits in place.
    const node: SceneNode = Object.assign(row, {
      fillGeometry: this.drawn(row.fillGeometry),
      strokeGeometry: this.drawn(row.strokeGeometry),
      childIds: sharedList([...row.childIds]),
      source: { ...source, editedFields: sharedList<string>(undefined), fig: { ...source.fig } },
      instanceOverrides: createInstanceOverrideState(),
      keyframeTracks: {},
      motionPresets: []
    })
    if (Object.keys(fields).length > 0) this.overridden.push({ node, fields })
    return node
  }

  /** Outlines where the layer draws them; those drawn as saved stay as they are. */
  private drawn(outlines: PackedOutline[]): GeometryPath[] {
    if (!outlines.some(({ transform }) => transform)) return outlines
    let drawn = this.outlines.get(outlines)
    if (!drawn) {
      drawn = outlines.map(({ windingRule, commandsBlob, transform }) => {
        if (!transform) return { windingRule, commandsBlob }
        const [m00, m10, m01, m11, tx, ty] = transform
        const moved = transformGeometryBlob(commandsBlob, m00, m01, m10, m11, tx, ty)
        return { windingRule, commandsBlob: moved }
      })
      this.outlines.set(outlines, drawn)
    }
    return drawn
  }
}

function overrideEntry(
  name: string,
  layer: SceneNode | undefined
): [InstanceOverrideField, unknown] {
  const missing = MISSING_SWAP.exec(name)
  if (!missing) return [name, layer && layerOverrideValue(layer, name)]
  const [sessionID, localID] = missing.slice(1).map(Number)
  return ['componentId', missingComponentSwap({ sessionID, localID })]
}
