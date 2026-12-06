//! Collection editing primitives for the Android port.
//! Motion and picker layout follow slot. original's crates/slot/src/editing.rs
//! (slot-cfw/slot, commit 34eb0388e1dc7ed2e798caa6f486b9425a4fbe8,
//! GPL-3.0-or-later). Android uses portable game IDs instead of Recent stems.
//! Modified for this port: no filesystem, renderer or input dependencies.
// SPDX-License-Identifier: GPL-3.0-or-later

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layout { Single, Pair, Trio, Carousel }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Choice { Collection(String), New }

pub(crate) fn choices<'a>(
    collections: impl IntoIterator<Item = (&'a str, &'a std::collections::BTreeSet<String>)>,
    games: &[String],
    can_create: bool,
) -> Vec<Choice> {
    let mut out: Vec<_> = collections.into_iter()
        .filter(|(_, members)| games.iter().any(|key| !members.contains(key)))
        .map(|(id, _)| Choice::Collection(id.to_owned())).collect();
    if can_create {
        if out.len() == 2 { out.insert(1, Choice::New); }
        else { out.push(Choice::New); }
    }
    out
}

pub(crate) fn layout(n: usize) -> Layout {
    match n { 0 | 1 => Layout::Single, 2 => Layout::Pair, 3 => Layout::Trio, _ => Layout::Carousel }
}

pub(crate) fn opening_pick(choices: &[Choice], last: Option<&str>) -> usize {
    last.and_then(|id| choices.iter().position(|choice|
        matches!(choice, Choice::Collection(key) if key == id)))
        .or_else(|| choices.iter().position(|choice| *choice == Choice::New))
        .unwrap_or(0)
}

pub(crate) fn step_pick(at: usize, delta: i32, n: usize) -> usize {
    if n == 0 { 0 } else { (at as i64 + i64::from(delta)).rem_euclid(n as i64) as usize }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Selection { keys: Vec<String> }

impl Selection {
    pub(crate) fn toggle(&mut self, key: String) {
        if let Some(at) = self.keys.iter().position(|k| k == &key) { self.keys.remove(at); }
        else { self.keys.push(key); }
    }
    pub(crate) fn keys(&self) -> &[String] { &self.keys }
}

pub(crate) const JIGGLE_DELAY_MS: u64 = 150;
const JIGGLE_RAMP_MS: u64 = 120;
const HOLD_JIGGLE_DEG: f32 = 2.2;
const HOLD_JIGGLE_HZ: f32 = 6.5;
const SOFT_JIGGLE_DEG: f32 = 1.6;
const SOFT_JIGGLE_MS: f32 = 420.0;
const NEIGHBOR_DIM: f32 = 0.75;

fn ramp(since: u64) -> f32 {
    (since.saturating_sub(JIGGLE_DELAY_MS) as f32 / JIGGLE_RAMP_MS as f32).clamp(0.0, 1.0)
}
pub(crate) fn hold_jiggle(since: u64) -> f32 {
    let secs = since.saturating_sub(JIGGLE_DELAY_MS) as f32 / 1000.0;
    HOLD_JIGGLE_DEG * ramp(since) * (secs * HOLD_JIGGLE_HZ * std::f32::consts::TAU).sin()
}
pub(crate) fn soft_jiggle(t: u64, phase: f32) -> f32 {
    SOFT_JIGGLE_DEG * ((t as f32 / SOFT_JIGGLE_MS + phase) * std::f32::consts::TAU).sin()
}
pub(crate) fn neighbor_dim(since: u64) -> f32 {
    1.0 + (NEIGHBOR_DIM - 1.0) * ramp(since)
}

/// Context, not a fixed four-option list. IDs are stable across navigation.
pub(crate) fn actions(add:bool, remove:bool, hide:bool, move_games:bool,
    add_favorites:bool, remove_favorites:bool) -> Vec<usize> {
    [add,remove,hide,move_games,add_favorites,remove_favorites].into_iter()
        .enumerate().filter_map(|(id,enabled)| enabled.then_some(id)).collect()
}
/// Remove the selected subsequence, then insert it as one block at a gap
/// in the remaining row. Preserve both groups' relative order.
pub(crate) fn move_group<T:Clone+PartialEq>(row:&[T],picked:&[T],gap:usize)->Vec<T> {
    let (group,mut rest):(Vec<T>,Vec<T>)=row.iter().cloned()
        .partition(|item|picked.contains(item));
    let gap=gap.min(rest.len());
    rest.splice(gap..gap,group);
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn picker_filters_existing_members_and_preserves_original_layout() {
        let a = BTreeSet::from(["gba/a".to_string()]);
        let b = BTreeSet::new();
        let c = BTreeSet::new();
        let keys = vec!["gba/a".to_string()];
        let list = choices([("a",&a),("b",&b),("c",&c)], &keys, true);
        assert_eq!(list, vec![Choice::Collection("b".into()), Choice::New, Choice::Collection("c".into())]);
        assert_eq!(layout(list.len()), Layout::Trio);
        assert_eq!(opening_pick(&list, Some("c")), 2);
        assert_eq!(opening_pick(&list, Some("missing")), 1);
        assert_eq!(step_pick(0,-1,list.len()),2);
        assert_eq!(step_pick(2,1,list.len()),0);
        assert!(choices([("a",&a)], &keys, false).is_empty());
        assert_eq!(layout(4), Layout::Carousel);
    }
    #[test]
    fn selection_is_portable_ordered_and_deduplicated() {
        let mut s = Selection::default();
        for key in ["gb/a","gba/a","gb/a","snes/a"] { s.toggle(key.into()); }
        assert_eq!(s.keys(), &["gba/a".to_string(),"snes/a".to_string()]);
    }
    #[test]
    fn context_never_lists_impossible_actions() {
        assert_eq!(actions(true,false,true,false,true,false),vec![0,2,4]);
        assert_eq!(actions(true,true,true,true,false,false),vec![0,1,2,3]);
        assert_eq!(actions(false,false,false,false,false,false),Vec::<usize>::new());
    }
    #[test]
    fn move_group_preserves_both_relative_orders() {
        assert_eq!(move_group(&["a","b","c","d","e"],&["d","b"],0),vec!["b","d","a","c","e"]);
        assert_eq!(move_group(&["a","b","c","d","e"],&["b","d"],3),vec!["a","c","e","b","d"]);
        assert_eq!(move_group(&["a","b","c"],&["b"],1),vec!["a","b","c"]);
    }
    #[test]
    fn original_motion_limits_and_delay() {
        assert_eq!(hold_jiggle(149),0.0);
        assert_eq!(neighbor_dim(149),1.0);
        assert_eq!(neighbor_dim(270),0.75);
        for t in 0..2000 {
            assert!(hold_jiggle(t).abs() <= 2.201);
            assert!(soft_jiggle(t,0.2).abs() <= 1.601);
        }
    }
}
