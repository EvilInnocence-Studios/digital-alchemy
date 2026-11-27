/** Strongly typed mirrors of crates/da-schema v1 structs. */

export type PortCardinality = "single" | "many";

export type ParamType =
  | "bool"
  | "int"
  | "float"
  | "string"
  | "enum"
  | "vec2"
  | "vec3"
  | "color_rgba"
  | "seed"
  | "material_ref"
  | "asset_query"
  | "curve_ramp";

export interface CurveKey {
  t: number;
  value: number;
}

export interface AssetQueryValue {
  tags: string[];
  style?: string | null;
}

export type ParamValue =
  | boolean
  | number
  | string
  | [number, number]
  | [number, number, number]
  | [number, number, number, number]
  | CurveKey[]
  | AssetQueryValue;

export interface VisibleWhen {
  param: string;
  eq?: ParamValue | null;
  ne?: ParamValue | null;
  in?: ParamValue[] | null;
  gt?: number | null;
  lt?: number | null;
}

export interface ParamSpec {
  id: string;
  label: string;
  type: ParamType;
  default: ParamValue;
  min?: number | null;
  max?: number | null;
  step?: number | null;
  unit?: string | null;
  options?: string[];
  group?: string | null;
  hint?: string | null;
  description?: string | null;
  visible_when?: VisibleWhen | null;
}

export interface InputPortSpec {
  name: string;
  type: string;
  required?: boolean;
  cardinality?: PortCardinality;
  description?: string | null;
}

export interface OutputPortSpec {
  name: string;
  type: string;
  description?: string | null;
}

export interface RuntimeSpec {
  kind: "builtin" | "native_dynamic" | "wasm_component";
  entry?: string | null;
}

export interface GeneratorManifest {
  $schema?: string | null;
  schema_version?: string;
  id: string;
  version: string;
  name: string;
  category: string;
  description?: string | null;
  runtime?: RuntimeSpec;
  capabilities?: string[];
  inputs?: InputPortSpec[];
  outputs?: OutputPortSpec[];
  parameters?: ParamSpec[];
}

export interface NodeUiState {
  x: number;
  y: number;
  width?: number | null;
  collapsed?: boolean;
  color?: string | null;
  group_id?: string | null;
}

export interface GraphNode {
  id: string;
  generator: string;
  version_req?: string;
  enabled?: boolean;
  seed_offset?: number;
  params: Record<string, ParamValue>;
  ui?: NodeUiState | null;
}

export interface NodePortRef {
  node: string;
  port: string;
}

export type EdgeSource = NodePortRef | { host_binding: string };

export interface GraphEdge {
  id: string;
  from: EdgeSource;
  to: NodePortRef;
  ui?: { reroute_points?: [number, number][] } | null;
}

export interface GraphOutput {
  node: string;
  port: string;
  layer?: string | null;
}

export interface ExposedParameter {
  id: string;
  label: string;
  target_node: string;
  target_param: string;
  group?: string | null;
}

export interface HostBindingInput {
  binding_id: string;
  port_type: string;
  optional?: boolean;
  description?: string | null;
}

export interface NodeGroup {
  id: string;
  label: string;
  color?: string | null;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface GraphDocument {
  $schema?: string | null;
  schema_version?: string;
  graph_id: string;
  name: string;
  description?: string | null;
  seed: number;
  exposed_parameters?: ExposedParameter[];
  host_bindings?: { inputs?: HostBindingInput[] };
  nodes: GraphNode[];
  edges: GraphEdge[];
  outputs: GraphOutput[];
  groups?: NodeGroup[];
  metadata?: Record<string, unknown>;
}

export interface ValidationDiagnostic {
  code: string;
  severity: "error" | "warning" | "info";
  message: string;
  node_id?: string | null;
  edge_id?: string | null;
}

export const PORT_COLORS: Record<string, string> = {
  SceneIR: "#4f8cff",
  Heightfield: "#34c759",
  Polygon2D: "#ff9f0a",
  CurveSet: "#ffd60a",
  FloorplanGraph: "#bf5af2",
  AssetCatalog: "#64d2ff",
  PointCloud: "#ff375f",
  Graph: "#2ec4b6",
};

export function portColor(portType?: string): string {
  if (!portType) return "#a0aec0";
  return PORT_COLORS[portType] ?? "#a0aec0";
}

export function isNodePortSource(src: EdgeSource): src is NodePortRef {
  return "node" in src && typeof src.node === "string";
}
