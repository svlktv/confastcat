// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk imports do not need a full transcode, waveform or 24-frame
//! strip for footage that exists only as a bin card. Playback and the
//! timeline request all three immediately when a video becomes relevant.

use std::collections::HashSet;

/// Four full queues on a four-worker machine. Count the whole project,
/// not just one drop: dragging in folders separately must not bypass it.
pub(super) const LARGE_BIN: usize = 16;

/// While a Media message runs, Studio.media is a blank placeholder.
/// Coalesce requests until the real pane and its cached pictures are back.
#[derive(Default)]
pub(super) struct DeferredScan {
    depth: usize,
    pending: bool,
}

impl DeferredScan {
    pub(super) fn begin(&mut self) {
        self.depth += 1;
    }

    pub(super) fn defer(&mut self) -> bool {
        if self.depth == 0 {
            return false;
        }
        self.pending = true;
        true
    }

    pub(super) fn end(&mut self) -> bool {
        self.depth -= 1;
        self.depth == 0 && std::mem::take(&mut self.pending)
    }
}

#[derive(Default)]
pub(super) struct ImportPlan {
    used: Option<HashSet<String>>,
}

impl ImportPlan {
    pub(super) fn new(
        count: usize,
        light: bool,
        clips: impl Iterator<Item = String>,
        source: Option<&str>,
    ) -> Self {
        let used = (light && count >= LARGE_BIN).then(|| {
            clips
                .chain(source.filter(|id| !id.is_empty()).map(str::to_owned))
                .collect()
        });
        Self { used }
    }

    pub(super) fn bulk(&self) -> bool {
        self.used.is_some()
    }

    pub(super) fn prepare(&self, id: &str) -> bool {
        self.used.as_ref().is_none_or(|used| used.contains(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confastcat_scan_waits_for_the_real_media_pane() {
        let mut scan = DeferredScan::default();
        assert!(!scan.defer());
        scan.begin();
        assert!(scan.defer());
        scan.begin();
        assert!(scan.defer());
        assert!(!scan.end());
        assert!(scan.end());
        assert!(!scan.defer());
        // A subsequent filter or focus change need not scan again.
        scan.begin();
        assert!(!scan.end());
    }

    #[test]
    fn confastcat_large_bin_works_on_demand_without_losing_clips() {
        let used = ["0", "0", "4", "23"].into_iter().map(str::to_owned);
        let plan = ImportPlan::new(70, true, used, Some("7"));
        assert!(plan.bulk());
        let video: Vec<_> = (0..35).filter(|i| plan.prepare(&i.to_string())).collect();
        assert_eq!(video, [0, 4, 7, 23]);
        let idle = ImportPlan::new(70, true, std::iter::empty(), None);
        assert!(!(0..35).any(|i| idle.prepare(&i.to_string())));
        let all = ImportPlan::new(70, true, (0..35).map(|i| i.to_string()), None);
        assert!((0..35).all(|i| all.prepare(&i.to_string())));
    }

    #[test]
    fn confastcat_later_drops_do_not_resubmit_earlier_work() {
        let mut pending = HashSet::new();
        for (total, added) in [(15, 15), (16, 0), (70, 0)] {
            let plan = ImportPlan::new(total, true, std::iter::empty(), None);
            let before = pending.len();
            for id in (0..total).map(|n| n.to_string()) {
                if plan.prepare(&id) {
                    pending.insert(id);
                }
            }
            assert_eq!(pending.len() - before, added);
        }
        let selected = ImportPlan::new(70, true, std::iter::empty(), Some("15"));
        assert!(selected.prepare("15") && pending.insert("15".to_owned()));
        assert_eq!(pending.len(), 16);
    }

    #[test]
    fn confastcat_small_bins_and_explicit_eager_mode_stay_eager() {
        for (size, light) in [(15, true), (70, false)] {
            let plan = ImportPlan::new(size, light, std::iter::empty(), None);
            assert!(!plan.bulk());
            assert!(plan.prepare("unused"));
        }
        let edge = ImportPlan::new(LARGE_BIN, true, std::iter::empty(), Some(""));
        assert!(edge.bulk());
        assert!(!edge.prepare(""));
    }
}
