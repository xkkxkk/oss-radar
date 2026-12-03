use serde_json::{json, Value};

fn defaults() -> Value {
    json!({
        "flashOnMessage": true,
        "badgeOnMessage": true,
        "backgroundMotion": true,
        "packagePreference": "ask"
    })
}

pub fn with_defaults(mut library: Value) -> Result<Value, String> {
    let map = library.as_object_mut().ok_or("更新中心数据格式异常")?;
    let settings = map.entry("settings").or_insert_with(defaults);
    let values = settings.as_object_mut().ok_or("设置格式异常")?;
    for (key, value) in defaults().as_object().expect("defaults are an object") {
        values.entry(key.clone()).or_insert_with(|| value.clone());
    }
    validate_settings(settings)?;
    Ok(library)
}

pub fn validate_settings(settings: &Value) -> Result<(), String> {
    let values = settings.as_object().ok_or("设置格式异常")?;
    for key in ["flashOnMessage", "badgeOnMessage", "backgroundMotion"] {
        if !values.get(key).map_or(false, Value::is_boolean) {
            return Err(format!("设置 {key} 格式异常"));
        }
    }
    if !matches!(values.get("packagePreference").and_then(Value::as_str), Some("ask" | "installer" | "portable")) {
        return Err("安装包偏好格式异常".into());
    }
    Ok(())
}

pub fn apply_patch(library: &mut Value, patch: &Value) -> Result<(), String> {
    let patch = patch.as_object().ok_or("设置补丁格式异常")?;
    let mut next = library.clone();
    let settings = next
        .get_mut("settings")
        .and_then(Value::as_object_mut)
        .ok_or("设置格式异常")?;
    for (key, value) in patch {
        match key.as_str() {
            "flashOnMessage" | "badgeOnMessage" | "backgroundMotion" if value.is_boolean() => {}
            "packagePreference" if matches!(value.as_str(), Some("ask" | "installer" | "portable")) => {}
            "flashOnMessage" | "badgeOnMessage" | "backgroundMotion" | "packagePreference" => {
                return Err(format!("设置 {key} 格式异常"));
            }
            _ => return Err(format!("不允许的设置 {key}")),
        }
        settings.insert(key.clone(), value.clone());
    }
    validate_settings(&next["settings"])?;
    *library = next;
    Ok(())
}
