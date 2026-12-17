//! What the review feature keeps on disk: the games still to review, the learning objective and
//! the reviews themselves. A review is kept as the page wrote it (method, moments, answers,
//! bookmark); this side only needs its `gameId`, `doneAt` and `skipped`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A learning objective (Curtis's "L/O"): what to look for in every review until it changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    pub text: String,
    /// Only the first this many minutes of a game are about it ("the first 8 minutes").
    #[serde(default)]
    pub until_min: Option<u32>,
    #[serde(default)]
    pub set_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewBook {
    /// Finished games not reviewed yet, oldest first.
    #[serde(default)]
    pub pending: Vec<i64>,
    #[serde(default)]
    pub objective: Option<Objective>,
    /// Objectives set before, newest last.
    #[serde(default)]
    pub past_objectives: Vec<Objective>,
    #[serde(default)]
    pub reviews: Vec<Value>,
}

/// More than this many games waiting and the oldest ones drop off: nobody reviews a backlog.
pub const MAX_PENDING: usize = 3;

pub fn game_id_of(review: &Value) -> Option<i64> {
    review.get("gameId").and_then(Value::as_i64)
}

fn finished(review: &Value) -> bool {
    review.get("doneAt").and_then(Value::as_i64).is_some()
}

impl ReviewBook {
    pub fn review(&self, game_id: i64) -> Option<&Value> {
        self.reviews.iter().find(|r| game_id_of(r) == Some(game_id))
    }

    pub fn is_reviewed(&self, game_id: i64) -> bool {
        self.review(game_id).is_some_and(finished)
    }

    /// A game just ended. Returns whether it became due.
    pub fn game_ended(&mut self, game_id: i64) -> bool {
        if game_id == 0 || self.pending.contains(&game_id) || self.is_reviewed(game_id) {
            return false;
        }
        self.pending.push(game_id);
        while self.pending.len() > MAX_PENDING {
            self.pending.remove(0);
        }
        true
    }

    /// Saves a review (draft or finished). A finished one is no longer due.
    pub fn save(&mut self, review: Value) -> Result<(), String> {
        let id = game_id_of(&review).ok_or("a review needs a gameId")?;
        if finished(&review) {
            self.pending.retain(|g| *g != id);
        }
        match self.reviews.iter_mut().find(|r| game_id_of(r) == Some(id)) {
            Some(slot) => *slot = review,
            None => self.reviews.push(review),
        }
        Ok(())
    }

    pub fn set_objective(&mut self, objective: Option<Objective>) {
        if let Some(old) = self.objective.take() {
            if objective.as_ref().map(|o| &o.text) != Some(&old.text) {
                self.past_objectives.push(old);
            }
        }
        self.objective = objective.filter(|o| !o.text.trim().is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_finished_game_is_due_until_its_review_is_done() {
        let mut book = ReviewBook::default();
        assert!(book.game_ended(7));
        assert!(!book.game_ended(7));
        book.save(json!({"gameId": 7, "moments": []})).unwrap();
        assert_eq!(book.pending, vec![7], "a draft doesn't count");
        book.save(json!({"gameId": 7, "moments": [], "doneAt": 1}))
            .unwrap();
        assert!(book.pending.is_empty());
        assert!(!book.game_ended(7), "a reviewed game doesn't come back");
        assert_eq!(book.reviews.len(), 1);
    }

    #[test]
    fn keeps_only_the_last_few_games_due() {
        let mut book = ReviewBook::default();
        for g in 1..=5 {
            book.game_ended(g);
        }
        assert_eq!(book.pending, vec![3, 4, 5]);
    }

    #[test]
    fn a_new_objective_keeps_the_old_one() {
        let mut book = ReviewBook::default();
        let lo = |t: &str| Objective {
            text: t.into(),
            until_min: Some(8),
            set_at: 0,
        };
        book.set_objective(Some(lo("Resets in the first 8 minutes")));
        book.set_objective(Some(lo("Resets in the first 8 minutes")));
        assert!(book.past_objectives.is_empty());
        book.set_objective(Some(lo("Trade when their support's engage is down")));
        assert_eq!(book.past_objectives.len(), 1);
        book.set_objective(None);
        assert!(book.objective.is_none());
        assert_eq!(book.past_objectives.len(), 2);
    }
}
