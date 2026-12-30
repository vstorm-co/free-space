//! Folders described in the rule file.

use freespace_scan::Tree;
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{Candidate, Catalog, Kind, Machine, environments};

const SMALLEST: u64 = 10_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine, catalog: &Catalog) -> Vec<Candidate> {
    catalog
        .known
        .iter()
        // A program installed in two ways, or an older version, may use more than one.
        .flat_map(|rule| rule.paths.iter().map(move |path| (rule, path)))
        .filter_map(|(rule, path)| {
            let id = tree.find(&machine.home.join(path))?;
            if tree.dir(id).allocated < SMALLEST {
                return None;
            }
            if let Some(program) = &rule.owner {
                let mut evidence = Evidence::new(Restore::NotKnown, Usage::NotChecked);
                evidence.holds.push(Hold::BelongsToProgram {
                    program: program.clone(),
                });
                let name = rule.name.clone();
                return Some(Candidate::in_tree(Kind::AppData, name, tree, id, evidence));
            }
            let mut evidence = Evidence::new(rule.restore(), machine.usage(&tree.path(id)));
            if let Some(reason) = &rule.cost {
                evidence.doubts.push(Doubt::Costly {
                    reason: reason.clone(),
                });
            }
            if rule.environments && environments::may_link_into(tree, id, &machine.home) {
                evidence.doubts.push(Doubt::Costly {
                    reason: environments::LINKED.into(),
                });
            }
            Some(Candidate {
                topic: Some(rule.topic),
                ..Candidate::in_tree(Kind::Known, rule.name.clone(), tree, id, evidence)
            })
        })
        .collect()
}
