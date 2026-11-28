use std::collections::BTreeMap;

use da_schema::{ParamSpec, ParamType, ParamValue, VisibleWhen};

#[allow(clippy::too_many_arguments)]
pub fn param_float(
    id: &str,
    label: &str,
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    unit: Option<&str>,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Float,
        default: ParamValue::Float(default),
        min: Some(min),
        max: Some(max),
        step: Some(step),
        unit: unit.map(str::to_string),
        options: vec![],
        group: Some(group.to_string()),
        hint: Some("slider".to_string()),
        description: None,
        visible_when,
        advanced: false,
    }
}

pub fn param_int(
    id: &str,
    label: &str,
    default: i64,
    min: i64,
    max: i64,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Int,
        default: ParamValue::Int(default),
        min: Some(min as f64),
        max: Some(max as f64),
        step: Some(1.0),
        unit: None,
        options: vec![],
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

pub fn param_bool(
    id: &str,
    label: &str,
    default: bool,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Bool,
        default: ParamValue::Bool(default),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: vec![],
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

pub fn param_str(id: &str, label: &str, default: &str, group: &str) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::String,
        default: ParamValue::String(default.to_string()),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: vec![],
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when: None,
        advanced: false,
    }
}

pub fn param_enum(
    id: &str,
    label: &str,
    default: &str,
    options: &[&str],
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Enum,
        default: ParamValue::String(default.to_string()),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: options.iter().map(|s| (*s).to_string()).collect(),
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

pub fn get_f32(params: &BTreeMap<String, ParamValue>, key: &str, default: f32) -> f32 {
    params
        .get(key)
        .and_then(ParamValue::as_f64)
        .unwrap_or(default as f64) as f32
}

pub fn get_i64(params: &BTreeMap<String, ParamValue>, key: &str, default: i64) -> i64 {
    params
        .get(key)
        .and_then(ParamValue::as_i64)
        .unwrap_or(default)
}

pub fn get_bool(params: &BTreeMap<String, ParamValue>, key: &str, default: bool) -> bool {
    params
        .get(key)
        .and_then(ParamValue::as_bool)
        .unwrap_or(default)
}

pub fn get_str<'a>(params: &'a BTreeMap<String, ParamValue>, key: &str, default: &'a str) -> &'a str {
    params
        .get(key)
        .and_then(ParamValue::as_str)
        .unwrap_or(default)
}

pub fn parse_csv_tags(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let t = part.trim();
        if !t.is_empty() && !out.iter().any(|existing: &String| existing == t) {
            out.push(t.to_string());
        }
    }
    out
}

pub fn parse_csv_weights(raw: &str) -> Vec<f32> {
    raw.split(',')
        .filter_map(|p| p.trim().parse::<f32>().ok())
        .map(|w| w.max(0.0))
        .collect()
}
