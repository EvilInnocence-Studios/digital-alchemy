//! ComfyUI-style primitive value source nodes (`Int`, `Float`, `String`, `Bool`, `TagList`)
//! that can be wired into any downstream node's parameter inputs or flow-control routers.

use std::collections::BTreeMap;
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_schema::{GeneratorManifest, OutputPortSpec, ParamValue, PortType, RuntimeSpec};

use crate::params::{
    get_bool, get_f32, get_i64, get_str, param_bool, param_float, param_int, param_str,
    parse_csv_tags,
};

pub struct IntValueGenerator;

impl Generator for IntValueGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.value_int".to_string(),
            version: "0.1.0".to_string(),
            name: "Int Value".to_string(),
            category: "Utilities/Values".to_string(),
            description: Some(
                "Outputs an integer value that can wire into any Int, Float, or Any node input."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "value".to_string(),
                port_type: PortType::Int,
                description: Some("Integer scalar output".to_string()),
            }],
            parameters: vec![param_int("value", "Value", 1, -100000, 100000, "Value", None)],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let v = get_i64(params, "value", 1);
        let mut out = PortMap::new();
        out.insert_single("value", PortData::param(ParamValue::Int(v)));
        Ok(out)
    }
}

pub struct FloatValueGenerator;

impl Generator for FloatValueGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.value_float".to_string(),
            version: "0.1.0".to_string(),
            name: "Float Value".to_string(),
            category: "Utilities/Values".to_string(),
            description: Some(
                "Outputs a floating-point value that can wire into any Float or Any node input."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "value".to_string(),
                port_type: PortType::Float,
                description: Some("Float scalar output".to_string()),
            }],
            parameters: vec![param_float(
                "value",
                "Value",
                1.0,
                -100000.0,
                100000.0,
                0.1,
                None,
                "Value",
                None,
            )],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let v = get_f32(params, "value", 1.0) as f64;
        let mut out = PortMap::new();
        out.insert_single("value", PortData::param(ParamValue::Float(v)));
        Ok(out)
    }
}

pub struct StringValueGenerator;

impl Generator for StringValueGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.value_string".to_string(),
            version: "0.1.0".to_string(),
            name: "String Value".to_string(),
            category: "Utilities/Values".to_string(),
            description: Some(
                "Outputs a text string that can wire into any String, Enum, or Any node input."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "value".to_string(),
                port_type: PortType::String,
                description: Some("String value output".to_string()),
            }],
            parameters: vec![param_str("value", "Value", "", "Value")],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let v = get_str(params, "value", "").to_string();
        let mut out = PortMap::new();
        out.insert_single("value", PortData::param(ParamValue::String(v)));
        Ok(out)
    }
}

pub struct BoolValueGenerator;

impl Generator for BoolValueGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.value_bool".to_string(),
            version: "0.1.0".to_string(),
            name: "Bool Value".to_string(),
            category: "Utilities/Values".to_string(),
            description: Some(
                "Outputs a boolean toggle that can wire into any Bool or Any node input."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "value".to_string(),
                port_type: PortType::Bool,
                description: Some("Boolean value output".to_string()),
            }],
            parameters: vec![param_bool("value", "Value", true, "Value", None)],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let v = get_bool(params, "value", true);
        let mut out = PortMap::new();
        out.insert_single("value", PortData::param(ParamValue::Bool(v)));
        Ok(out)
    }
}

pub struct TagListValueGenerator;

impl Generator for TagListValueGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.value_tags".to_string(),
            version: "0.1.0".to_string(),
            name: "Tag List".to_string(),
            category: "Utilities/Tagging".to_string(),
            description: Some(
                "Creates a reusable TagList from comma-separated tags for Tagger or Select by Tag."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "tags".to_string(),
                port_type: PortType::TagList,
                description: Some("List of tags".to_string()),
            }],
            parameters: vec![param_str("tags", "Tags (CSV)", "residential", "Tagging")],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let tags = parse_csv_tags(get_str(params, "tags", ""));
        let mut out = PortMap::new();
        out.insert_single("tags", PortData::TagList(Arc::new(tags)));
        Ok(out)
    }
}
