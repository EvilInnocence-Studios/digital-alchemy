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
  advanced?: boolean;
}

export interface InputPortSpec {
  name: string;
  type: string;
  required?: boolean;
  cardinality?: PortCardinality;
  description?: string | null;
  default_param?: ParamSpec | null;
  fallback_params?: string[];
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
  label?: string | null;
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

export const SUBGRAPH_GENERATOR_PREFIX = "da.subgraph:";

export interface SubgraphInputPort {
  name: string;
  type: string;
  targetNode: string;
  targetPort: string;
  cardinality?: PortCardinality;
}

export interface SubgraphOutputPort {
  name: string;
  type: string;
  sourceNode: string;
  sourcePort: string;
}

export interface SubgraphDefinition {
  id: string;
  name: string;
  category?: string;
  nodes: GraphNode[];
  edges: GraphEdge[];
  inputs: SubgraphInputPort[];
  outputs: SubgraphOutputPort[];
  ioUi?: {
    inputsPos: { x: number; y: number };
    outputsPos: { x: number; y: number };
  };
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

export function isSubgraphGenerator(generatorId: string): boolean {
  return generatorId.startsWith(SUBGRAPH_GENERATOR_PREFIX);
}

export function getSubgraphDefId(generatorId: string): string | null {
  return isSubgraphGenerator(generatorId)
    ? generatorId.slice(SUBGRAPH_GENERATOR_PREFIX.length)
    : null;
}

export function getSubgraphDefinitions(
  graph: GraphDocument | null,
): Record<string, SubgraphDefinition> {
  const raw = graph?.metadata?.subgraphs;
  if (!raw || typeof raw !== "object") return {};
  return raw as Record<string, SubgraphDefinition>;
}

export function buildSubgraphManifest(
  def: SubgraphDefinition,
): GeneratorManifest {
  return {
    id: `${SUBGRAPH_GENERATOR_PREFIX}${def.id}`,
    version: "1.0.0",
    name: def.name,
    category: def.category || "Subgraphs",
    description: `Reusable ComfyUI-style subgraph (${def.nodes.length} inner nodes). Double-click to edit.`,
    runtime: { kind: "builtin" },
    inputs: def.inputs.map((inp) => ({
      name: inp.name,
      type: inp.type,
      required: false,
      cardinality: inp.cardinality ?? "single",
    })),
    outputs: def.outputs.map((out) => ({
      name: out.name,
      type: out.type,
    })),
    parameters: [],
  };
}

export function resolveManifestForGenerator(
  generatorId: string,
  plugins: Record<string, GeneratorManifest>,
  subgraphs: Record<string, SubgraphDefinition>,
): GeneratorManifest | undefined {
  const defId = getSubgraphDefId(generatorId);
  if (defId) {
    const def = subgraphs[defId];
    return def ? buildSubgraphManifest(def) : undefined;
  }
  return plugins[generatorId];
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
  TagList: "#f472b6",
  SubdivisionAlgorithm: "#a78bfa",
  "Custom:da.skyscraper.profile": "#38bdf8",
  "Custom:da.skyscraper.facade": "#fb923c",
  "Custom:da.skyscraper.crown": "#facc15",
  Bool: "#f87171",
  Int: "#38bdf8",
  Float: "#22d3ee",
  String: "#fbbf24",
  Vec2: "#a3e635",
  Vec3: "#4ade80",
  ColorRgba: "#ec4899",
  Any: "#e2e8f0",
};

export function portColor(portType?: string): string {
  if (!portType) return "#a0aec0";
  return PORT_COLORS[portType] ?? "#a0aec0";
}

export function portsCompatible(srcType?: string, dstType?: string): boolean {
  if (!srcType || !dstType) return false;
  return (
    srcType === dstType ||
    srcType === "Any" ||
    dstType === "Any" ||
    (srcType === "Int" && dstType === "Float")
  );
}

export function paramTypeToPortType(paramType: ParamType): string {
  switch (paramType) {
    case "bool":
      return "Bool";
    case "int":
    case "seed":
      return "Int";
    case "float":
      return "Float";
    case "string":
    case "enum":
    case "material_ref":
      return "String";
    case "vec2":
      return "Vec2";
    case "vec3":
      return "Vec3";
    case "color_rgba":
      return "ColorRgba";
    case "asset_query":
      return "TagList";
    case "curve_ramp":
      return "Custom:curve_ramp";
  }
}

export function paramSpecToInputPort(spec: ParamSpec): InputPortSpec {
  return {
    name: spec.id,
    type: paramTypeToPortType(spec.type),
    required: false,
    cardinality: "single",
    description: spec.description,
    default_param: spec,
  };
}

/**
 * Resolves any wireable input port on a generator manifest: checks explicit `inputs` first,
 * then falls back to `parameters` (ComfyUI-style unified parameter inputs).
 */
export function resolveInputPortSpec(
  manifest: GeneratorManifest | undefined,
  portName: string,
): InputPortSpec | undefined {
  if (!manifest) return undefined;
  const explicit = manifest.inputs?.find((i) => i.name === portName);
  if (explicit) return explicit;
  const param = manifest.parameters?.find((p) => p.id === portName);
  return param ? paramSpecToInputPort(param) : undefined;
}

/**
 * Returns the set of parameter IDs hidden because a connected parent input port lists them
 * in `fallback_params` (e.g. `pos_x, pos_z, width, depth` hidden when `footprint` is wired).
 */
export function getHiddenFallbackParams(
  manifest: GeneratorManifest | undefined,
  connectedInputs: ReadonlySet<string>,
): Set<string> {
  const hidden = new Set<string>();
  if (!manifest) return hidden;
  for (const inp of manifest.inputs ?? []) {
    if (connectedInputs.has(inp.name) && inp.fallback_params) {
      for (const pid of inp.fallback_params) {
        hidden.add(pid);
      }
    }
  }
  return hidden;
}

export function isNodePortSource(src: EdgeSource): src is NodePortRef {
  return "node" in src && typeof src.node === "string";
}
