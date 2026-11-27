export type ExportFormat = "glb" | "duf" | "usda" | "obj";

export type SeedMode = "fixed" | "increment" | "randomize";

export interface JobRecord {
  job_id: string;
  status: "queued" | "running" | "completed" | "failed" | "cancelled";
  progress: number;
  stage: string;
  output_path?: string;
  content_hash?: string;
  nodes_executed?: number;
  cache_hits?: number;
  l2_cache_hits?: number;
  error?: string;
}

export interface CacheStats {
  nodesExecuted: number;
  cacheHits: number;
  l2CacheHits: number;
}
