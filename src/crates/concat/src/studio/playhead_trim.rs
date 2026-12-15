// SPDX-License-Identifier: AGPL-3.0-or-later
//! Playhead trims do not require selecting a clip.

use super::*;
use concat_doc::commands::MIN_LEN;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayheadSide {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TrimBlocked {
    NoClip,
    LinkedTrack,
}

fn contains(clip: &Item, at: Tick) -> bool {
    clip.start <= at && at < doc_view::end(clip)
}

fn can_cut(clip: &Item, at: Tick, side: PlayheadSide) -> bool {
    let end = doc_view::end(clip);
    clip.start < at
        && at < end
        && match side {
            PlayheadSide::Left => end - at >= MIN_LEN.dur(),
            PlayheadSide::Right => at - clip.start >= MIN_LEN.dur(),
        }
}

fn protected_lanes(doc: &Doc, locked: impl Fn(LaneId) -> bool) -> Vec<LaneId> {
    doc_view::lanes(doc)
        .into_iter()
        .filter(|&id| locked(id) || doc_view::lane(doc, id).is_none_or(|lane| !lane.visible))
        .collect()
}

/// Only a selected clip covering this time wins. Otherwise choose the
/// uppermost footage, then still image, then an audible standalone clip.
fn target(doc: &Doc, selected: &[ItemId], at: Tick, protected: &[LaneId]) -> Option<ItemId> {
    doc_view::items(doc)
        .into_iter()
        .filter(|(_, clip)| contains(clip, at) && !protected.contains(&clip.lane))
        .filter_map(|(id, clip)| {
            let priority = if selected.contains(&id) {
                4
            } else {
                match doc_view::kind(doc, clip) {
                    Kind::Video => 3,
                    Kind::Image => 2,
                    Kind::Audio
                        if clip
                            .link
                            .as_ref()
                            .is_none_or(|l| l.kind != model::LinkKind::SoundOf)
                            && doc_view::lane(doc, clip.lane).is_some_and(|lane| !lane.muted)
                            && !clip.sound.muted =>
                    {
                        1
                    }
                    _ => return None,
                }
            };
            // items() is bottom to top, max_by_key takes the last.
            Some((priority, id))
        })
        .max_by_key(|&(priority, _)| priority)
        .map(|(_, id)| id)
}

fn trim_plan(
    doc: &Doc,
    ids: &[ItemId],
    at: Tick,
    side: PlayheadSide,
    ripple: bool,
    protected: Vec<LaneId>,
) -> Result<(Command, Vec<ItemId>), TrimBlocked> {
    let sequence = doc_view::showing(doc);
    let mut group = std::collections::BTreeSet::new();
    for &id in ids {
        let Some(clip) = doc_view::item(doc, id) else {
            continue;
        };
        if !can_cut(clip, at, side)
            || protected.contains(&clip.lane)
            || doc_view::sequence_of(doc, clip) != sequence
        {
            continue;
        }
        let picture = clip
            .link
            .as_ref()
            .filter(|link| link.kind == model::LinkKind::SoundOf)
            .map_or(id, |link| link.to);
        let Some(base) = doc_view::item(doc, picture) else {
            return Err(TrimBlocked::LinkedTrack);
        };
        if !group.insert(picture) {
            continue;
        }
        let tied = doc.items.index().tied_to(picture).filter(|&sound| {
            doc_view::item(doc, sound)
                .and_then(|clip| clip.link.as_ref())
                .is_some_and(|link| link.kind == model::LinkKind::SoundOf)
        });
        for part in std::iter::once(picture).chain(tied) {
            let Some(clip) = doc_view::item(doc, part) else {
                return Err(TrimBlocked::LinkedTrack);
            };
            // Never move only part of a pair or force a manually realigned
            // sound clip onto the picture's start.
            if protected.contains(&clip.lane)
                || doc_view::sequence_of(doc, clip) != sequence
                || clip.start != base.start
                || clip.len != base.len
                || !can_cut(clip, at, side)
            {
                return Err(TrimBlocked::LinkedTrack);
            }
            group.insert(part);
        }
    }
    if group.is_empty() {
        return Err(TrimBlocked::NoClip);
    }
    let items: Vec<_> = group.into_iter().collect();
    let command = Command::TrimClipsAt {
        items: items.clone(),
        at,
        edge: match side {
            PlayheadSide::Left => TrimEdge::Head,
            PlayheadSide::Right => TrimEdge::Tail,
        },
        ripple,
        protected,
    };
    Ok((command, items))
}

impl Studio {
    /// The tray and the keyboard use the displayed timeline cursor, not the
    /// source monitor's private clock or the temporary hover preview.
    pub fn delete_to_playhead(&mut self, side: PlayheadSide) {
        if !self.timeline_available_for_trim() {
            return;
        }
        let at = doc_view::tick(f64::from(self.playhead));
        let doc = self.committed();
        let protected = protected_lanes(doc, |lane| self.lane_locked(lane));
        let ids = target(doc, &self.selected_ids(), at, &protected)
            .into_iter()
            .collect::<Vec<_>>();
        self.apply_playhead_trim(&ids, at, side, protected);
    }

    /// A right-click operation deliberately names which clip(s) to trim.
    pub(super) fn delete_clips_to_playhead(&mut self, ids: &[String], side: PlayheadSide) {
        if !self.timeline_available_for_trim() {
            return;
        }
        let at = doc_view::tick(f64::from(self.playhead));
        let protected = protected_lanes(self.committed(), |lane| self.lane_locked(lane));
        let ids: Vec<ItemId> = ids
            .iter()
            .filter_map(|text| doc_view::parse(text))
            .collect();
        self.apply_playhead_trim(&ids, at, side, protected);
    }

    fn timeline_available_for_trim(&mut self) -> bool {
        if self.session.is_none() {
            return false;
        }
        if self.source.is_some() {
            self.notify(&t("studio.trimTimelineNotSource"), false);
            return false;
        }
        if self.voiceover.recording() {
            self.notify(&t("voiceover.playheadHeld"), false);
            return false;
        }
        self.flush_commit();
        true
    }

    fn apply_playhead_trim(
        &mut self,
        ids: &[ItemId],
        at: Tick,
        side: PlayheadSide,
        protected: Vec<LaneId>,
    ) {
        let (command, ids) = match trim_plan(
            self.committed(),
            ids,
            at,
            side,
            self.prefs.magnetic(),
            protected.clone(),
        ) {
            Ok(plan) => plan,
            Err(reason) => {
                let message = match reason {
                    TrimBlocked::NoClip => t("studio.parkPlayheadInsideClip"),
                    TrimBlocked::LinkedTrack => t("studio.trimLinkedTrack"),
                };
                self.notify(&message, true);
                return;
            }
        };
        let revision = self.revision;
        self.host.monitor.cancel_prefetch();
        let command = doc_view::sweep_strays_except(&self.document, command, &ids, &protected);
        self.apply(command);
        if self.revision != revision && side == PlayheadSide::Left {
            // Magnetic trim brings this frame back to the cut's start.
            // Seek without pausing the transport.
            if let Some(start) = ids
                .iter()
                .filter_map(|&id| doc_view::item(self.committed(), id).map(|clip| clip.start))
                .min()
                && start < at
            {
                self.seek(doc_view::secs(start) as f32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc_view::bench::Bench;
    use concat_doc::model::MediaKind;

    #[test]
    fn confastcat_targets_footage_with_no_or_stale_selection() {
        let mut b = Bench::new();
        let a = b.main_lane();
        let z = b.lane(0);
        let middle = b.lane(1);
        let video = b.add_media("v.mov", MediaKind::Video, 5.0);
        let audio = b.add_media("a.wav", MediaKind::Audio, 5.0);
        let lower = b.add_clip(video, a, 0.0);
        let upper = b.add_clip(video, z, 0.0);
        let stale = b.add_clip(video, z, 5.0);
        let sound = b.add_clip(audio, middle, 0.0);
        let at = doc_view::tick(2.0);
        assert_eq!(target(b.doc(), &[], at, &[]), Some(upper));
        assert_eq!(target(b.doc(), &[stale], at, &[]), Some(upper));
        assert_eq!(target(b.doc(), &[sound], at, &[]), Some(sound));
        assert_eq!(target(b.doc(), &[upper], at, &[z]), Some(lower));
        assert_eq!(target(b.doc(), &[], at, &[z, a]), Some(sound));
        assert!(target(b.doc(), &[], doc_view::tick(20.0), &[]).is_none());
    }

    #[test]
    fn confastcat_linked_trim_refuses_protected_audio_and_noop_edges() {
        let mut b = Bench::new();
        let a = b.main_lane();
        let m = b.add_media("v.mov", MediaKind::Video, 5.0);
        let p = b.add_clip(m, a, 0.0);
        let s: ItemId = b
            .apply(&Command::DetachAudio { item: p })
            .created
            .unwrap()
            .typed()
            .unwrap();
        let track = doc_view::item(b.doc(), s).unwrap().lane;
        let at = doc_view::tick(2.0);
        assert_eq!(
            trim_plan(b.doc(), &[p], at, PlayheadSide::Left, false, vec![track]).err(),
            Some(TrimBlocked::LinkedTrack)
        );
        assert_eq!(
            trim_plan(b.doc(), &[p], Tick::ZERO, PlayheadSide::Left, false, vec![]).err(),
            Some(TrimBlocked::NoClip)
        );
        let (edit, group) =
            trim_plan(b.doc(), &[p, s], at, PlayheadSide::Left, false, vec![]).unwrap();
        assert_eq!(group.len(), 2);
        b.apply(&edit);
        assert_eq!(doc_view::item(b.doc(), p).unwrap().start, at);
        assert_eq!(doc_view::item(b.doc(), s).unwrap().start, at);
    }
}
