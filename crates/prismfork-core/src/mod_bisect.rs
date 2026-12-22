// SPDX-License-Identifier: GPL-3.0-only
//! Pure binary-search Mod Bisect state machine for locating a crashing mod.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BisectOutcome {
    InProgress,
    FoundSuspect(String),
    NoSuspectFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModBisectState {
    pub original_enabled: Vec<String>,
    pub pinned: BTreeSet<String>,
    pub suspects: Vec<String>,
    pub active_batch: Vec<String>,
    pub step: usize,
    pub outcome: BisectOutcome,
}

impl ModBisectState {
    pub fn start(enabled_mods: Vec<String>, pinned: impl IntoIterator<Item = String>) -> Self {
        let pinned_set: BTreeSet<String> = pinned.into_iter().collect();
        let suspects: Vec<String> = enabled_mods
            .iter()
            .filter(|m| !pinned_set.contains(*m))
            .cloned()
            .collect();

        let mut state = Self {
            original_enabled: enabled_mods,
            pinned: pinned_set,
            suspects,
            active_batch: Vec::new(),
            step: 0,
            outcome: BisectOutcome::InProgress,
        };
        state.advance_batch();
        state
    }

    fn advance_batch(&mut self) {
        if self.suspects.is_empty() {
            self.active_batch.clear();
            self.outcome = BisectOutcome::NoSuspectFound;
            return;
        }
        if self.suspects.len() == 1 {
            self.active_batch = self.suspects.clone();
            self.outcome = BisectOutcome::FoundSuspect(self.suspects[0].clone());
            return;
        }
        let mid = self.suspects.len() / 2;
        self.active_batch = self.suspects[..mid].to_vec();
        self.step += 1;
    }

    /// Mods that should currently be enabled for this bisect test step.
    pub fn currently_enabled(&self) -> Vec<String> {
        let mut out: Vec<String> = self.pinned.iter().cloned().collect();
        out.extend(self.active_batch.iter().cloned());
        out.sort();
        out
    }

    /// Record whether the current `active_batch` crashed (`true`) or worked (`false`).
    pub fn record_result(&mut self, crashed: bool) {
        if self.outcome != BisectOutcome::InProgress {
            return;
        }
        if crashed {
            self.suspects = self.active_batch.clone();
        } else {
            let batch_set: BTreeSet<&str> = self.active_batch.iter().map(|s| s.as_str()).collect();
            self.suspects.retain(|m| !batch_set.contains(m.as_str()));
        }
        self.advance_batch();
    }

    /// Exact list to restore on completion or abort.
    pub fn restore_list(&self) -> &[String] {
        &self.original_enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_single_crashing_mod() {
        let mods = vec![
            "api.jar".to_string(),
            "a.jar".to_string(),
            "b.jar".to_string(),
            "bad.jar".to_string(),
            "d.jar".to_string(),
        ];
        let mut s = ModBisectState::start(mods.clone(), ["api.jar".to_string()]);
        assert!(s.currently_enabled().contains(&"api.jar".to_string()));
        while s.outcome == BisectOutcome::InProgress {
            let has_bad = s.active_batch.iter().any(|m| m == "bad.jar");
            s.record_result(has_bad);
        }
        assert_eq!(s.outcome, BisectOutcome::FoundSuspect("bad.jar".to_string()));
        assert_eq!(s.restore_list(), mods.as_slice());
    }
}
