use serde_json::{json, Value};
use std::collections::HashSet;

/// Applies a validated bulk operation without touching links, favorites or release dedupe data.
pub fn apply(library: &mut Value, ids: &[String], action: &str) -> Result<(), String> {
    if !matches!(action, "read" | "unread" | "delete") {
        return Err("未知消息操作".into());
    }
    let selected: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let items = library
        .get_mut("notifications")
        .and_then(Value::as_array_mut)
        .ok_or("消息数据异常")?;
    if action == "delete" {
        items.retain(|notice| !selected.contains(notice["id"].as_str().unwrap_or("")));
    } else {
        let read = action == "read";
        for notice in items {
            if selected.contains(notice["id"].as_str().unwrap_or("")) {
                notice["read"] = json!(read);
            }
        }
    }
    Ok(())
}
