use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

use crate::application::features::review::book::Objective;
use crate::application::features::review::service::ReviewService;

/// Everything the review pages need: { pending, reminded, objective, pastObjectives, reviews, blockQueue }.
#[tauri::command]
pub fn review_book(review: State<'_, Arc<ReviewService>>) -> Value {
    let mut v = serde_json::to_value(review.book()).unwrap_or_else(|_| json!({}));
    v["blockQueue"] = json!(review.blocks_queue());
    v
}

/// Saves a review; one with `doneAt` (or `skipped`) set is finished and no longer due.
#[tauri::command]
pub fn review_save(
    review_data: Value,
    review: State<'_, Arc<ReviewService>>,
) -> Result<(), String> {
    review.save(review_data)
}

#[tauri::command]
pub fn review_set_objective(objective: Option<Objective>, review: State<'_, Arc<ReviewService>>) {
    review.set_objective(objective);
}
