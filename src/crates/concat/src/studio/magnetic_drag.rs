// SPDX-License-Identifier: AGPL-3.0-or-later
//! Horizontal drag on the main magnetic picture track.

use super::*;

/// Reorder only the span crossed by the gesture. Use the gaps between its
/// old slots, so a picture reordered elsewhere cannot collapse an
/// intentional gap or move clips after the affected span.
pub(super) fn plan(
    doc: &Doc,
    lane: LaneId,
    selection: &[ItemId],
    primary: ItemId,
    shift: TickDur,
    reach: TickDur,
    locked: impl Fn(LaneId) -> bool,
) -> Vec<ClipMove> {
    if shift == TickDur::ZERO {
        return Vec::new();
    }
    let row: Vec<_> = doc_view::on_lane(doc, lane).collect();
    let Some(first) = row.iter().position(|(id, _)| selection.contains(id)) else {
        return Vec::new();
    };
    let last = first + selection.len() - 1;
    let Some(group) = row.get(first..=last) else {
        return Vec::new();
    };
    let picture = |clip: &Item| matches!(doc_view::kind(doc, clip), Kind::Video | Kind::Image);
    if !group
        .iter()
        .all(|(id, clip)| selection.contains(id) && picture(clip))
        || !group.iter().any(|(id, _)| *id == primary)
    {
        // A non-contiguous selection must not drag the gaps' other clips
        // along or fall through into the ordinary "lift above" rule.
        return Vec::new();
    }
    let low = row[..first]
        .iter()
        .rposition(|(_, clip)| !picture(clip))
        .map_or(0, |i| i + 1);
    let high = row[last + 1..]
        .iter()
        .position(|(_, clip)| !picture(clip))
        .map_or(row.len(), |i| last + 1 + i);
    let start = group[0].1.start;
    let end = doc_view::end(group[group.len() - 1].1);
    let middle = |start: Tick, end: Tick| Tick::new(start.get() + (end - start).get() / 2);
    let want = middle(start, end) + shift;
    let slot = row[low..high]
        .iter()
        .filter(|(id, _)| !selection.contains(id))
        .take_while(|(_, clip)| middle(clip.start, doc_view::end(clip)) <= want)
        .count()
        + low;
    let mut moves = Vec::new();
    if slot == first {
        // The group fits between these neighbours before the press, hence
        // this interval is nonempty. Snap with exact document ticks, not
        // the rounded seconds sent by the widgets: two touching edges
        // must never leave a one-tick crack in the exported cut.
        let span = end - start;
        let left = first
            .checked_sub(1)
            .map_or(Tick::ZERO, |i| doc_view::end(row[i].1));
        let right = row.get(last + 1).map_or(Tick::MAX, |(_, clip)| clip.start) - span;
        let want = (start + shift).clamp(left, right);
        let at = [left, right]
            .into_iter()
            .min_by_key(|target| (*target - want).get().unsigned_abs())
            .filter(|target| (*target - want).get().unsigned_abs() <= reach.get().max(1) as u64)
            .unwrap_or(want);
        if at != start {
            let by = at - start;
            moves.extend(group.iter().map(|(id, clip)| ClipMove {
                item: *id,
                start: clip.start + by,
                lane: Some(lane),
            }));
        }
    } else {
        let from = first.min(slot);
        let to = last.max(slot + group.len() - 1);
        let mut order: Vec<_> = row[from..=to]
            .iter()
            .copied()
            .filter(|(id, _)| !selection.contains(id))
            .collect();
        order.splice(slot - from..slot - from, group.iter().copied());
        let gap_at = |index: usize| row[index + 1].1.start - doc_view::end(row[index].1);
        let mut other_gaps = (from..to).filter(|&i| i < first || i >= last).map(gap_at);
        let mut at = row[from].1.start;
        for (index, (id, clip)) in order.into_iter().enumerate() {
            let old_index = from + index;
            if clip.start != at {
                moves.push(ClipMove {
                    item: id,
                    start: at,
                    lane: Some(lane),
                });
            }
            at += clip.len;
            if old_index < to {
                at += if slot <= old_index && old_index < slot + group.len() - 1 {
                    gap_at(first + old_index - slot)
                } else {
                    other_gaps.next().unwrap_or(TickDur::ZERO)
                };
            }
        }
    }

    // Keep an aligned detached sound with the picture(s) that moved. A
    // blocked, desynchronised, or occupied sound track refuses the whole
    // reorder rather than shifting half the pair or lifting anything.
    let mut companions = Vec::new();
    for step in &moves {
        let Some(picture) = doc_view::item(doc, step.item) else {
            return Vec::new();
        };
        for id in doc.items.index().tied_to(step.item) {
            let Some(sound) = doc_view::item(doc, id) else {
                continue;
            };
            if !sound
                .link
                .as_ref()
                .is_some_and(|link| link.kind == model::LinkKind::SoundOf)
            {
                continue;
            }
            if sound.start != picture.start
                || sound.len != picture.len
                || locked(sound.lane)
                || doc_view::lane(doc, sound.lane).is_none_or(|lane| !lane.visible)
            {
                return Vec::new();
            }
            companions.push(ClipMove {
                item: id,
                start: step.start,
                lane: Some(sound.lane),
            });
        }
    }
    let ids: Vec<_> = companions.iter().map(|step| step.item).collect();
    for (index, step) in companions.iter().enumerate() {
        let Some(clip) = doc_view::item(doc, step.item) else {
            return Vec::new();
        };
        if !doc_view::is_free(doc, clip.lane, step.start, clip.len, &ids)
            || companions[..index].iter().any(|other| {
                other.lane == step.lane
                    && doc_view::item(doc, other.item).is_some_and(|p| {
                        step.start < other.start + p.len && other.start < step.start + clip.len
                    })
            })
        {
            return Vec::new();
        }
    }
    moves.extend(companions);
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc_view::bench::Bench;
    use concat_doc::model::MediaKind;

    #[test]
    fn confastcat_drag_reorders_one_clip_and_preserves_a_contiguous_group() {
        let mut b = Bench::new();
        let lane = b.main_lane();
        let f = b.add_media("v.mov", MediaKind::Video, 5.);
        let ids = [0., 5., 10., 15.].map(|start| b.add_clip(f, lane, start));
        let positions =
            |b: &Bench| ids.map(|id| doc_view::secs(doc_view::item(b.doc(), id).unwrap().start));
        let moves = plan(
            b.doc(),
            lane,
            &ids[..2],
            ids[0],
            doc_view::dur(15.),
            TickDur::ZERO,
            |_| false,
        );
        assert!(moves.iter().all(|step| step.lane == Some(lane)));
        b.apply(&Command::MoveClips { moves });
        assert_eq!(positions(&b), [10., 15., 0., 5.]);
        let moves = plan(
            b.doc(),
            lane,
            &[ids[0]],
            ids[0],
            doc_view::dur(-11.),
            TickDur::ZERO,
            |_| false,
        );
        b.apply(&Command::MoveClips { moves });
        assert_eq!(positions(&b), [0., 15., 5., 10.]);
        assert_eq!(doc_view::lanes(b.doc()).len(), 4);
        assert!(
            plan(
                b.doc(),
                lane,
                &[ids[0], ids[1]],
                ids[0],
                doc_view::dur(20.),
                TickDur::ZERO,
                |_| false
            )
            .is_empty()
        );
    }

    #[test]
    fn confastcat_drag_keeps_manual_gaps_and_moves_aligned_sound_only() {
        let mut b = Bench::new();
        let lane = b.main_lane();
        let m = b.add_media("v.mov", MediaKind::Video, 3.);
        let a = b.add_clip(m, lane, 2.);
        let z = b.add_clip(m, lane, 8.);
        let sound = b
            .apply(&Command::DetachAudio { item: a })
            .created
            .unwrap()
            .typed::<ItemId>()
            .unwrap();
        let track = doc_view::item(b.doc(), sound).unwrap().lane;
        let delta = doc_view::dur(6.);
        assert!(
            plan(b.doc(), lane, &[a], a, delta, TickDur::ZERO, |id| id
                == track)
            .is_empty()
        );
        let moves = plan(b.doc(), lane, &[a], a, delta, TickDur::ZERO, |_| false);
        b.apply(&Command::MoveClips { moves });
        assert_eq!(
            doc_view::item(b.doc(), z).unwrap().start,
            doc_view::tick(2.)
        );
        assert_eq!(
            doc_view::item(b.doc(), a).unwrap().start,
            doc_view::tick(8.)
        );
        assert_eq!(
            doc_view::item(b.doc(), sound).unwrap().start,
            doc_view::tick(8.)
        );
    }
    #[test]
    fn confastcat_drag_snaps_both_edges_to_the_exact_tick_at_every_zoom() {
        for scale in [0.0007_f32, 0.003, 0.02, 0.2] {
            for from_left in [true, false] {
                let mut b = Bench::new();
                let lane = b.main_lane();
                let m = b.add_media("v.mov", MediaKind::Video, 7.111_111);
                let adjacent_start = doc_view::tick(14_001.123_456);
                let moving_start = if from_left { 14_000.0 - 20.0 } else { 14_040.0 };
                let id = b.add_clip(m, lane, moving_start);
                let other = b.add_clip(m, lane, doc_view::secs(adjacent_start));
                let clip = doc_view::item(b.doc(), id).unwrap();
                let neighbour = doc_view::item(b.doc(), other).unwrap();
                let target = if from_left {
                    neighbour.start - clip.len
                } else {
                    doc_view::end(neighbour)
                };
                let delta = doc_view::dur(
                    f64::from(doc_view::dur_secs(target - clip.start) as f32)
                        + f64::from(scale) * if from_left { -0.30 } else { 0.30 },
                );
                let moves = plan(
                    b.doc(),
                    lane,
                    &[id],
                    id,
                    delta,
                    doc_view::dur(f64::from(scale) * 8.),
                    |_| false,
                );
                assert_eq!(moves.len(), 1);
                assert_eq!((moves[0].start, moves[0].lane), (target, Some(lane)));
                b.apply(&Command::MoveClips { moves });
                assert_eq!(doc_view::item(b.doc(), id).unwrap().start, target);
            }
        }
    }
}
