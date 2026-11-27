import type {
  GeneratorManifest,
  GraphDocument,
  ValidationDiagnostic,
} from "../types/schema";
import type { ExportFormat, JobRecord } from "../types/daemon";

function getSessionToken(): string {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="da-token"]');
  return meta?.content ?? "";
}

async function apiJson<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = {
    Authorization: `Bearer ${getSessionToken()}`,
  };
  const init: RequestInit = { method, headers };
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  const resp = await fetch(path, init);
  if (!resp.ok) {
    throw new Error(await resp.text());
  }
  return (await resp.json()) as T;
}

export async function fetchPlugins(): Promise<Record<string, GeneratorManifest>> {
  return apiJson<Record<string, GeneratorManifest>>("GET", "/v1/plugins");
}

export async function fetchExamples(): Promise<Record<string, GraphDocument>> {
  return apiJson<Record<string, GraphDocument>>("GET", "/v1/examples");
}

export async function validateGraph(
  graph: GraphDocument,
): Promise<ValidationDiagnostic[]> {
  const res = await apiJson<{ diagnostics?: ValidationDiagnostic[] }>(
    "POST",
    "/v1/graphs/validate",
    graph,
  );
  return res.diagnostics ?? [];
}

export async function submitAndPollJob(
  graph: GraphDocument,
  lod: number,
  exportFormat: ExportFormat,
  onProgress?: (stage: string, progress: number) => void,
): Promise<{ record: JobRecord; artifact: ArrayBuffer }> {
  const submitted = await apiJson<JobRecord>("POST", "/v1/jobs", {
    graph,
    lod,
    export_format: exportFormat,
  });

  let rec = submitted;
  while (rec.status === "running" || rec.status === "queued") {
    await new Promise((resolve) => setTimeout(resolve, 60));
    rec = await apiJson<JobRecord>("GET", `/v1/jobs/${submitted.job_id}`);
    onProgress?.(rec.stage || "running", rec.progress || 0);
  }
  if (rec.status !== "completed") {
    throw new Error(rec.error || rec.status);
  }

  const artResp = await fetch(`/v1/jobs/${rec.job_id}/artifact`, {
    headers: { Authorization: `Bearer ${getSessionToken()}` },
  });
  if (!artResp.ok) {
    throw new Error(`Artifact fetch failed (${artResp.status})`);
  }
  const artifact = await artResp.arrayBuffer();
  return { record: rec, artifact };
}
