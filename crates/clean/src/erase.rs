//! Deletes Docker volumes and images for good, because the user said so. Docker has no
//! Trash, so this is the only removal without a way back. It is asked for on its own and
//! never happens together with something else.

use freespace_rules::{Candidate, Catalog, Kind, Location, Machine, Resource, recheck, remove};
use freespace_verdict::{Doubt, Verdict};

use crate::{Cleaner, Refusal, Removed, Stage};

/// Whether the user may choose to delete it for good.
///
/// Docker keeps what any container needs, also a stopped one, so that is not offered.
pub fn can_erase(candidate: &Candidate) -> bool {
    let Verdict::Decide { doubts } = &candidate.verdict else {
        return false;
    };
    candidate.kind == Kind::Docker
        && matches!(
            candidate.location,
            Location::Docker(Resource::Volume(_) | Resource::Image(_))
        )
        && !doubts
            .iter()
            .any(|d| matches!(d, Doubt::UsedByStopped { .. } | Doubt::UsageNotChecked))
}

impl Cleaner {
    /// Deletes one volume or image. It has to look the same as during the scan.
    ///
    /// # Errors
    /// After any error except a timeout the candidate is where it was.
    pub fn erase(
        &mut self,
        candidate: &Candidate,
        machine: &Machine,
        catalog: &Catalog,
    ) -> Result<Removed, Refusal> {
        let Location::Docker(resource) = &candidate.location else {
            return Err(Refusal::UnexpectedPlace);
        };
        if !can_erase(candidate) {
            return Err(Refusal::UnexpectedPlace);
        }
        let fresh = recheck(candidate, machine, catalog)?.ok_or(Refusal::Gone)?;
        if !can_erase(&fresh) {
            return Err(Refusal::NoLongerSafe(fresh.verdict));
        }
        // An image never changes, and its size depends on the other ones. A volume with the
        // same name may have new data, or belong to another Docker chosen since the scan.
        let same = fresh.allocated == candidate.allocated && fresh.evidence == candidate.evidence;
        if matches!(resource, Resource::Volume(_)) && !same {
            return Err(Refusal::Gone);
        }

        let entry = self.entry(candidate)?;
        self.journal.start(&entry)?;
        let answer = remove(resource);
        let stage = match answer {
            Ok(true) => Stage::Done,
            Ok(false) => Stage::PutBack,
            Err(_) => Stage::Interrupted,
        };
        self.journal.stage(&entry.id, stage)?;
        if !answer? {
            // Without `--force` it does so when a container was made in the meantime.
            return Err(Refusal::UsedMeanwhile);
        }
        Ok(Removed {
            entry,
            kept: None,
            unfinished: None,
        })
    }
}
