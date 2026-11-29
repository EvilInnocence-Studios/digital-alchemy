//! Independent Skyscraper Style Nodes (`Profile`, `Facade`, and `Crown` strategies).
//!
//! Each node emits a typed `Custom:da.skyscraper.{profile,facade,crown}` payload carrying its
//! style identifier, style-specific parameters, and semantic tags — allowing artists to mix,
//! match, tag-filter, or feed pools of styles through `Random Chooser` / `Index Switch` into
//! one or more `Skyscraper` generators.

use std::collections::BTreeMap;
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_schema::{GeneratorManifest, OutputPortSpec, ParamValue, PortType, RuntimeSpec};
use serde::Serialize;

use crate::params::{get_f32, get_i64, get_str, param_float, param_int, param_str};

pub const PROFILE_STYLE_MIME: &str = "da.skyscraper.profile";
pub const FACADE_STYLE_MIME: &str = "da.skyscraper.facade";
pub const CROWN_STYLE_MIME: &str = "da.skyscraper.crown";

#[derive(Debug, Clone, Serialize)]
struct ProfileStylePayload {
    style: String,
    tier_count: i64,
    setback_strength: f32,
    twist_total_deg: f32,
    mechanical_interval: i64,
}

#[derive(Debug, Clone, Serialize)]
struct FacadeStylePayload {
    style: String,
    bay_width: f32,
    glass_material: String,
    structure_material: String,
    metal_material: String,
}

#[derive(Debug, Clone, Serialize)]
struct CrownStylePayload {
    style: String,
    spire_height: f32,
}

fn custom_json_port<T: Serialize>(mime: &str, payload: &T, tags: Vec<String>) -> PortData {
    let bytes = serde_json::to_vec(payload).unwrap_or_default();
    PortData::Custom {
        mime: mime.to_string(),
        bytes: Arc::new(bytes),
        tags,
    }
}

// =============================================================================
// 1. Skyscraper Profile Style Nodes (`Architecture/Skyscraper/Profiles`)
// =============================================================================

pub struct SkyscraperProfileStyleGenerator {
    pub id: &'static str,
    pub style_key: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub default_tiers: i64,
    pub default_setback: f64,
    pub supports_twist: bool,
    pub default_twist_deg: f64,
}

impl Generator for SkyscraperProfileStyleGenerator {
    fn manifest(&self) -> GeneratorManifest {
        let mut parameters = vec![
            param_int(
                "tier_count",
                "Profile Tiers",
                self.default_tiers,
                2,
                6,
                "Profile",
                None,
            ),
            param_float(
                "setback_strength",
                "Setback / Morph Strength",
                self.default_setback,
                0.05,
                0.45,
                0.02,
                None,
                "Profile",
                None,
            )
            .as_advanced(),
            param_int(
                "mechanical_interval",
                "Mechanical Band Interval",
                16,
                0,
                40,
                "Profile",
                None,
            )
            .as_advanced(),
        ];
        if self.supports_twist {
            parameters.insert(
                1,
                param_float(
                    "twist_total_deg",
                    "Total Twist Angle",
                    self.default_twist_deg,
                    -90.0,
                    90.0,
                    5.0,
                    Some("degrees"),
                    "Profile",
                    None,
                ),
            );
        }

        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: self.id.to_string(),
            version: "0.1.0".to_string(),
            name: self.display_name.to_string(),
            category: "Architecture/Skyscraper/Profiles".to_string(),
            description: Some(self.description.to_string()),
            runtime: RuntimeSpec::default(),
            capabilities: vec!["ISkyscraperProfile".to_string()],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "profile".to_string(),
                port_type: PortType::Custom(PROFILE_STYLE_MIME.to_string()),
                description: Some("Skyscraper vertical profile style specification".to_string()),
            }],
            parameters,
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let payload = ProfileStylePayload {
            style: self.style_key.to_string(),
            tier_count: get_i64(params, "tier_count", self.default_tiers).clamp(2, 6),
            setback_strength: get_f32(params, "setback_strength", self.default_setback as f32)
                .clamp(0.05, 0.45),
            twist_total_deg: get_f32(params, "twist_total_deg", self.default_twist_deg as f32)
                .clamp(-90.0, 90.0),
            mechanical_interval: get_i64(params, "mechanical_interval", 16).clamp(0, 40),
        };
        let mut out = PortMap::new();
        out.insert_single(
            "profile",
            custom_json_port(
                PROFILE_STYLE_MIME,
                &payload,
                vec!["skyscraper_profile".to_string(), self.style_key.to_string()],
            ),
        );
        Ok(out)
    }
}

// =============================================================================
// 2. Skyscraper Facade Style Nodes (`Architecture/Skyscraper/Facades`)
// =============================================================================

pub struct SkyscraperFacadeStyleGenerator {
    pub id: &'static str,
    pub style_key: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub default_bay_width: f64,
    pub default_glass_mat: &'static str,
    pub default_structure_mat: &'static str,
    pub default_metal_mat: &'static str,
}

impl Generator for SkyscraperFacadeStyleGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: self.id.to_string(),
            version: "0.1.0".to_string(),
            name: self.display_name.to_string(),
            category: "Architecture/Skyscraper/Facades".to_string(),
            description: Some(self.description.to_string()),
            runtime: RuntimeSpec::default(),
            capabilities: vec!["ISkyscraperFacade".to_string()],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "facade".to_string(),
                port_type: PortType::Custom(FACADE_STYLE_MIME.to_string()),
                description: Some("Skyscraper facade system specification".to_string()),
            }],
            parameters: vec![
                param_float(
                    "bay_width",
                    "Facade Bay Width",
                    self.default_bay_width,
                    1.8,
                    6.0,
                    0.2,
                    Some("meters"),
                    "Facade",
                    None,
                ),
                param_str(
                    "glass_material",
                    "Glass Material Slot",
                    self.default_glass_mat,
                    "Materials",
                )
                .as_advanced(),
                param_str(
                    "structure_material",
                    "Structure Material Slot",
                    self.default_structure_mat,
                    "Materials",
                )
                .as_advanced(),
                param_str(
                    "metal_material",
                    "Metal Trim Material Slot",
                    self.default_metal_mat,
                    "Materials",
                )
                .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let payload = FacadeStylePayload {
            style: self.style_key.to_string(),
            bay_width: get_f32(params, "bay_width", self.default_bay_width as f32).clamp(1.8, 6.0),
            glass_material: get_str(params, "glass_material", self.default_glass_mat).to_string(),
            structure_material: get_str(params, "structure_material", self.default_structure_mat)
                .to_string(),
            metal_material: get_str(params, "metal_material", self.default_metal_mat).to_string(),
        };
        let mut out = PortMap::new();
        out.insert_single(
            "facade",
            custom_json_port(
                FACADE_STYLE_MIME,
                &payload,
                vec!["skyscraper_facade".to_string(), self.style_key.to_string()],
            ),
        );
        Ok(out)
    }
}

// =============================================================================
// 3. Skyscraper Crown Style Nodes (`Architecture/Skyscraper/Crowns`)
// =============================================================================

pub struct SkyscraperCrownStyleGenerator {
    pub id: &'static str,
    pub style_key: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub has_spire: bool,
    pub default_spire_height: f64,
}

impl Generator for SkyscraperCrownStyleGenerator {
    fn manifest(&self) -> GeneratorManifest {
        let parameters = if self.has_spire {
            vec![param_float(
                "spire_height",
                "Spire Height",
                self.default_spire_height,
                5.0,
                80.0,
                1.0,
                Some("meters"),
                "Crown",
                None,
            )]
        } else {
            vec![]
        };

        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: self.id.to_string(),
            version: "0.1.0".to_string(),
            name: self.display_name.to_string(),
            category: "Architecture/Skyscraper/Crowns".to_string(),
            description: Some(self.description.to_string()),
            runtime: RuntimeSpec::default(),
            capabilities: vec!["ISkyscraperCrown".to_string()],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "crown".to_string(),
                port_type: PortType::Custom(CROWN_STYLE_MIME.to_string()),
                description: Some("Skyscraper rooftop crown specification".to_string()),
            }],
            parameters,
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let payload = CrownStylePayload {
            style: self.style_key.to_string(),
            spire_height: get_f32(params, "spire_height", self.default_spire_height as f32)
                .clamp(5.0, 80.0),
        };
        let mut out = PortMap::new();
        out.insert_single(
            "crown",
            custom_json_port(
                CROWN_STYLE_MIME,
                &payload,
                vec!["skyscraper_crown".to_string(), self.style_key.to_string()],
            ),
        );
        Ok(out)
    }
}

/// Returns all 15 independent Skyscraper Profile (6), Facade (4), and Crown (5) style nodes.
pub fn skyscraper_style_generators() -> Vec<Arc<dyn Generator>> {
    vec![
        // --- 6 Profile Styles ---
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.setback_art_deco",
            style_key: "setback_art_deco",
            display_name: "Profile: Art Deco Setback",
            description: "Classic stepped wedding-cake setback skyscraper silhouette.",
            default_tiers: 4,
            default_setback: 0.24,
            supports_twist: false,
            default_twist_deg: 0.0,
        }),
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.tapered_modern",
            style_key: "tapered_modern",
            display_name: "Profile: Tapered Modern",
            description: "Sleek continuously tapering contemporary high-rise profile.",
            default_tiers: 4,
            default_setback: 0.20,
            supports_twist: false,
            default_twist_deg: 0.0,
        }),
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.cantilever_shift",
            style_key: "cantilever_shift",
            display_name: "Profile: Cantilever Shift",
            description: "Asymmetrically shifted cantilevered tower blocks with sky terraces.",
            default_tiers: 4,
            default_setback: 0.22,
            supports_twist: false,
            default_twist_deg: 0.0,
        }),
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.bundled_tubes",
            style_key: "bundled_tubes",
            display_name: "Profile: Bundled Tubes",
            description: "Multi-tube structural cluster stepping back at staggered heights.",
            default_tiers: 5,
            default_setback: 0.24,
            supports_twist: false,
            default_twist_deg: 0.0,
        }),
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.twisted_sculptural",
            style_key: "twisted_sculptural",
            display_name: "Profile: Twisted Sculptural",
            description: "Helically twisting sculptural tower rotating floor-by-floor.",
            default_tiers: 5,
            default_setback: 0.16,
            supports_twist: true,
            default_twist_deg: 40.0,
        }),
        Arc::new(SkyscraperProfileStyleGenerator {
            id: "com.da.skyscraper.profile.mixed",
            style_key: "mixed",
            display_name: "Profile: Mixed Multi-Morph",
            description: "Hybrid vertical silhouette combining setbacks, tapers, shifts, and twist.",
            default_tiers: 4,
            default_setback: 0.22,
            supports_twist: true,
            default_twist_deg: 25.0,
        }),
        // --- 4 Facade Styles ---
        Arc::new(SkyscraperFacadeStyleGenerator {
            id: "com.da.skyscraper.facade.glass_curtain",
            style_key: "glass_curtain",
            display_name: "Facade: Glass Curtain Wall",
            description: "Reflective floor-to-ceiling glass curtain wall with slim mullions.",
            default_bay_width: 3.4,
            default_glass_mat: "skyscraper_glass_curtain",
            default_structure_mat: "skyscraper_stone_cladding",
            default_metal_mat: "skyscraper_dark_aluminum",
        }),
        Arc::new(SkyscraperFacadeStyleGenerator {
            id: "com.da.skyscraper.facade.art_deco_stone",
            style_key: "art_deco_stone",
            display_name: "Facade: Art Deco Stone",
            description: "Vertical limestone piers and recessed spandrel windows.",
            default_bay_width: 3.0,
            default_glass_mat: "skyscraper_glass_curtain",
            default_structure_mat: "skyscraper_stone_cladding",
            default_metal_mat: "skyscraper_dark_aluminum",
        }),
        Arc::new(SkyscraperFacadeStyleGenerator {
            id: "com.da.skyscraper.facade.diagrid_modern",
            style_key: "diagrid_modern",
            display_name: "Facade: Modern Diagrid",
            description: "Expressive diagonal steel exoskeleton over glazed curtain bays.",
            default_bay_width: 4.0,
            default_glass_mat: "skyscraper_glass_curtain",
            default_structure_mat: "skyscraper_stone_cladding",
            default_metal_mat: "skyscraper_dark_aluminum",
        }),
        Arc::new(SkyscraperFacadeStyleGenerator {
            id: "com.da.skyscraper.facade.brutalist_grid",
            style_key: "brutalist_grid",
            display_name: "Facade: Brutalist Grid",
            description: "Deep precast structural concrete waffle grid with shadowed glazing.",
            default_bay_width: 3.6,
            default_glass_mat: "skyscraper_glass_curtain",
            default_structure_mat: "skyscraper_stone_cladding",
            default_metal_mat: "skyscraper_dark_aluminum",
        }),
        // --- 5 Crown Styles ---
        Arc::new(SkyscraperCrownStyleGenerator {
            id: "com.da.skyscraper.crown.flat_parapet",
            style_key: "flat_parapet",
            display_name: "Crown: Flat Parapet",
            description: "Clean modern rooftop parapet with mechanical penthouse enclosure.",
            has_spire: false,
            default_spire_height: 0.0,
        }),
        Arc::new(SkyscraperCrownStyleGenerator {
            id: "com.da.skyscraper.crown.stepped_deco",
            style_key: "stepped_deco",
            display_name: "Crown: Stepped Art Deco",
            description: "Illuminated tiered Art Deco ziggurat crown cap.",
            has_spire: false,
            default_spire_height: 0.0,
        }),
        Arc::new(SkyscraperCrownStyleGenerator {
            id: "com.da.skyscraper.crown.sloped_glass",
            style_key: "sloped_glass",
            display_name: "Crown: Sloped Glass",
            description: "Dramatic angled glazed atrium roof slice.",
            has_spire: false,
            default_spire_height: 0.0,
        }),
        Arc::new(SkyscraperCrownStyleGenerator {
            id: "com.da.skyscraper.crown.spire",
            style_key: "spire",
            display_name: "Crown: Spire",
            description: "Sculpted crown pedestal topped with a tall architectural spire mast.",
            has_spire: true,
            default_spire_height: 28.0,
        }),
        Arc::new(SkyscraperCrownStyleGenerator {
            id: "com.da.skyscraper.crown.helipad",
            style_key: "helipad",
            display_name: "Crown: Rooftop Helipad",
            description: "Elevated circular rooftop helipad deck with safety rim.",
            has_spire: false,
            default_spire_height: 0.0,
        }),
    ]
}
