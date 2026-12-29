//! Folders described in the rule file.

use freespace_scan::Tree;
use freespace_verdict::{Doubt, Evidence};

use crate::{Candidate, Catalog, Kind, Machine};

const SMALLEST: u64 = 10_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine, catalog: &Catalog) -> Vec<Candidate> {
    catalog
        .known
        .iter()
        .filter_map(|rule| {
            let id = rule
                .paths
                .iter()
                .find_map(|p| tree.find(&machine.home.join(p)))?;
            if tree.dir(id).allocated < SMALLEST {
                return None;
            }
            let mut evidence = Evidence::new(rule.restore(), machine.usage(&tree.path(id)));
            if let Some(reason) = &rule.cost {
                evidence.doubts.push(Doubt::Costly {
                    reason: reason.clone(),
                });
            }
            Some(Candidate {
                topic: Some(rule.topic),
                ..Candidate::in_tree(Kind::Known, rule.name.clone(), tree, id, evidence)
            })
        })
        .collect()
}
