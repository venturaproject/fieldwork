import type { Branch } from "@/domain/branch";
import type { WorkOrder } from "@/domain/work-order";
import type { BranchRuntimeStatus } from "@/domain/branch-runtime-status";

export type { WorkOrder } from "@/domain/work-order";

export type FaultToxic = {
  name: string;
  type: string;
  stream: "upstream" | "downstream";
  toxicity: number;
  attributes: Record<string, number>;
};

export type SyncDecision = {
  id: number;
  previous_operation_id: string;
  replacement_operation_id: string;
  actor_email: string;
  reason: string;
  decided_at: string;
};

export type SyncInsight = {
  summary: string;
  provider: string;
  model: string;
};

const endpoint = (branch: Branch, path: string) => `/agent/${branch.id}/api/v1${path}`;

async function ensureOk(response: Response, fallback: string) {
  if (!response.ok) {
    if (response.status === 401) throw new Error("Tu sesión caducó. Inicia sesión de nuevo.");
    throw new Error(fallback);
  }
  return response;
}

export async function listWorkOrders(branch: Branch): Promise<WorkOrder[]> {
  const response = await ensureOk(await fetch(endpoint(branch, "/work-orders?limit=200&offset=0")), "No se pudo cargar la actividad.");
  return response.json() as Promise<WorkOrder[]>;
}

export async function createWorkOrder(branch: Branch, description: string): Promise<WorkOrder> {
  const response = await ensureOk(await fetch(endpoint(branch, "/work-orders"), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ description }),
  }), "No se pudo guardar el parte.");
  return response.json() as Promise<WorkOrder>;
}

export async function retryWorkOrder(branch: Branch, id: string, reason: string): Promise<WorkOrder> {
  const response = await ensureOk(
    await fetch(endpoint(branch, `/work-orders/${id}/retry`), {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ reason }),
    }),
    "No se pudo volver a enviar el parte.",
  );
  return response.json() as Promise<WorkOrder>;
}

export async function listWorkOrderSyncHistory(branch: Branch, id: string): Promise<SyncDecision[]> {
  const response = await ensureOk(
    await fetch(endpoint(branch, `/work-orders/${id}/sync-history`)),
    "No se pudo cargar el historial de resolución.",
  );
  return response.json() as Promise<SyncDecision[]>;
}

export function recoveryHintKey(reason: string) {
  const normalized = reason.toLowerCase();
  if (normalized.includes("unsupported") || normalized.includes("invalid operation")) return "recoveryUnsupported";
  if (normalized.includes("sequence") || normalized.includes("conflict")) return "recoverySequence";
  if (normalized.includes("unauthorized") || normalized.includes("forbidden") || normalized.includes("credential")) return "recoveryCredentials";
  return "recoveryReview";
}

export async function syncBranch(branch: Branch): Promise<number> {
  const response = await ensureOk(await fetch(endpoint(branch, "/sync"), { method: "POST" }), "No se pudo solicitar la sincronización.");
  return response.json() as Promise<number>;
}

export async function generateSyncInsight(branch: Branch): Promise<SyncInsight> {
  const response = await ensureOk(
    await fetch(endpoint(branch, "/ai/sync-insight"), { method: "POST" }),
    "No se pudo generar la orientación de IA.",
  );
  return response.json() as Promise<SyncInsight>;
}

export async function centralIsOnline(): Promise<boolean> {
  try {
    const response = await fetch("/central/health", { cache: "no-store" });
    return response.ok;
  } catch {
    return false;
  }
}

export async function listBranchRuntimeStatus(): Promise<BranchRuntimeStatus[]> {
  const response = await fetch("/central/api/v1/branches/status", { cache: "no-store" });
  if (!response.ok) throw new Error("Branch operational status is unavailable.");
  return response.json() as Promise<BranchRuntimeStatus[]>;
}

const faultToxicNames = [
  "fieldwork-disconnect-up",
  "fieldwork-disconnect-down",
  "fieldwork-latency-up",
  "fieldwork-latency-down",
];

export async function listDevelopmentFaults(): Promise<FaultToxic[]> {
  const response = await fetch("/faults/proxies/central/toxics", { cache: "no-store" });
  if (!response.ok) throw new Error("Development fault controls are unavailable.");
  return response.json() as Promise<FaultToxic[]>;
}

async function deleteDevelopmentToxic(name: string) {
  const response = await fetch(`/faults/proxies/central/toxics/${name}`, { method: "DELETE" });
  if (!response.ok && response.status !== 404) throw new Error("Could not clear the previous network fault.");
}

async function setDevelopmentToxics(toxics: Array<Pick<FaultToxic, "name" | "type" | "stream" | "attributes">>) {
  await Promise.all(faultToxicNames.map(deleteDevelopmentToxic));
  for (const toxic of toxics) {
    const response = await fetch("/faults/proxies/central/toxics", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ ...toxic, toxicity: 1 }),
    });
    if (!response.ok) throw new Error("Could not apply the network fault.");
  }
}

export async function disconnectDevelopmentBranches() {
  await setDevelopmentToxics([
    { name: "fieldwork-disconnect-up", type: "limit_data", stream: "upstream", attributes: { bytes: 0 } },
    { name: "fieldwork-disconnect-down", type: "limit_data", stream: "downstream", attributes: { bytes: 0 } },
  ]);
}

export async function addDevelopmentLatency(milliseconds: number) {
  const latency = Math.max(0, Math.min(5_000, Math.round(milliseconds)));
  if (latency === 0) return restoreDevelopmentConnection();
  await setDevelopmentToxics([
    { name: "fieldwork-latency-up", type: "latency", stream: "upstream", attributes: { latency, jitter: 0 } },
    { name: "fieldwork-latency-down", type: "latency", stream: "downstream", attributes: { latency, jitter: 0 } },
  ]);
}

export async function restoreDevelopmentConnection() {
  await Promise.all(faultToxicNames.map(deleteDevelopmentToxic));
}
