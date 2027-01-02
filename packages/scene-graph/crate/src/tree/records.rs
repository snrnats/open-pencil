//! The record each layer is converted from, with its instance layers combined.

use std::rc::Rc;

use open_pencil_fig::index::RecordId;
use open_pencil_fig::model::NodeChange;
use open_pencil_fig::{Properties, Result};

use super::links::links;
use super::overrides::overrides;
use super::source::sources;
use super::{Details, LayerId, Place, Source, Tree};
use crate::variables::Variables;

/// The records a tree's layers are converted from, each combined when first asked for and then
/// kept, so every step that reads the layers shares them.
pub struct LayerRecords<'t> {
    tree: &'t Tree<'t>,
    /// By the tree's parts.
    parts: Vec<Properties<'t>>,
}

impl<'t> LayerRecords<'t> {
    /// The field values of a loaded page's occurrences, by the page's record.
    pub fn page(&self, page: RecordId) -> Option<&Properties<'t>> {
        self.parts.get(*self.tree.page_parts.get(&page)?)
    }

    /// What the document says about every layer beside its own fields, given its variables.
    pub fn details(&self, variables: &Variables) -> Result<Details> {
        let links = links(self.tree, self)?;
        let overrides = overrides(self.tree, self, &links)?;
        let sources = sources(self.tree, self, &links, &overrides, variables)?;
        Ok(Details {
            links,
            overrides,
            sources,
        })
    }

    /// The field values of every expansion the tree's layers come from: its loaded pages, and the
    /// components they use from elsewhere with the containers above them.
    pub fn parts(&self) -> &[Properties<'t>] {
        &self.parts
    }
}

impl Tree<'_> {
    /// The records the layers are converted from.
    pub fn records(&self) -> Result<LayerRecords<'_>> {
        let parts = self.parts.iter();
        let parts = parts.map(|part| self.records.properties(&part.expansion));
        Ok(LayerRecords {
            tree: self,
            parts: parts.collect::<Result<_>>()?,
        })
    }

    /// The layer an occurrence made, which is not the one it became where another expansion placed
    /// that first.
    pub(super) fn made_from(&self, place: Place) -> Option<LayerId> {
        let layer = *self.parts[place.part].layers.get(place.occurrence)?;
        layer.filter(|&layer| self[layer].source == Source::Placed(place))
    }

    /// Visits every layer that has a record, with the record's fields as the layer holds them. The
    /// layers another layer is drawn with have none.
    pub(super) fn each_record(
        &self,
        records: &LayerRecords<'_>,
        mut visit: impl FnMut(LayerId, &Rc<NodeChange>),
    ) -> Result<()> {
        for (part, (expanded, fields)) in self.parts.iter().zip(&records.parts).enumerate() {
            for occurrence in expanded.layers.keys() {
                if let Some(layer) = self.made_from(Place { part, occurrence }) {
                    visit(layer, &fields.of(occurrence)?);
                }
            }
        }
        Ok(())
    }
}
