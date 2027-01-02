//! The tree's layers as an editor holds them: each layer's own fields with its place in the tree,
//! its links, what it changes from its component, and what it keeps of its record.

use std::collections::BTreeMap;

use open_pencil_fig::expand::OccurrenceId;
use serde::Serialize;
use typed_index_collections::TiVec;

use super::rows::{Source as KeptSource, TreeRow};
use super::{Details, Place, Source, Tree};
use crate::convert::{ComponentProperties, Kind, Layer};

/// A whole layer, which `packages/scene-graph/src/packed/layers.ts` reads.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedLayer<'l> {
    #[serde(flatten)]
    fields: OwnFields,
    id: &'l str,
    parent_id: Option<&'l str>,
    child_ids: Vec<&'l str>,
    /// The fields an instance changes, without their values, which the layers show.
    instance_overrides: BTreeMap<&'l str, Vec<String>>,
    source: KeptSource<'l>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum OwnFields {
    Converted(Box<Layer>),
    /// A layer another is drawn with, which so far has only its kind.
    #[serde(rename_all = "camelCase")]
    Generated {
        node_type: Kind,
    },
}

impl<'l> OpenedLayer<'l> {
    fn of(row: TreeRow<'l>, fields: OwnFields) -> Self {
        Self {
            fields,
            id: row.id,
            parent_id: row.parent_id,
            child_ids: row.child_ids,
            instance_overrides: row.overrides,
            source: row.source,
        }
    }

    /// The layer with the links its tree gives it in place of those its record names.
    fn converted(row: TreeRow<'l>, mut layer: Layer) -> Self {
        let links = row.links;
        layer.component_id = row.component_id.map(Into::into);
        layer.component.properties = ComponentProperties {
            component_property_definitions: links.component_property_definitions.clone(),
            component_property_references: links.component_property_references.clone(),
            component_property_assignments: links.component_property_assignments.clone(),
            component_property_values: links.component_property_values.clone(),
            variant_prop_specs: layer.component.properties.variant_prop_specs,
        };
        Self::of(row, OwnFields::Converted(layer.into()))
    }
}

impl Details {
    /// The tree's layers made from a part of it (`LayerRecords::parts`), given the layer each of
    /// the part's occurrences makes.
    pub fn opened<'l>(
        &'l self,
        tree: &'l Tree<'_>,
        part: usize,
        layers: TiVec<OccurrenceId, Option<Layer>>,
    ) -> impl Iterator<Item = OpenedLayer<'l>> {
        let placed = layers.into_iter_enumerated();
        placed.filter_map(move |(occurrence, layer)| {
            let at = tree.made_from(Place { part, occurrence })?;
            Some(OpenedLayer::converted(self.row(tree, at), layer?))
        })
    }

    /// The tree's layers no part makes: those another layer is drawn with.
    pub fn opened_generated<'l>(
        &'l self,
        tree: &'l Tree<'_>,
    ) -> impl Iterator<Item = OpenedLayer<'l>> {
        tree.ids().filter_map(move |at| match tree[at].source {
            Source::Placed(_) => None,
            Source::Generated(_, generated) => {
                let node_type = generated.kind();
                let fields = OwnFields::Generated { node_type };
                Some(OpenedLayer::of(self.row(tree, at), fields))
            }
        })
    }
}
