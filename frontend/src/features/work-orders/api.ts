import type { Branch } from "@/domain/branch";
import type { WorkOrder } from "@/domain/work-order";
import type { BranchRuntimeStatus } from "@/domain/branch-runtime-status";

export type { WorkOrder } from "@/domain/work-order";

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

export async function retryWorkOrder(branch: Branch, id: string): Promise<WorkOrder> {
  const response = await ensureOk(
    await fetch(endpoint(branch, `/work-orders/${id}/retry`), { method: "POST" }),
    "No se pudo volver a enviar el parte.",
  );
  return response.json() as Promise<WorkOrder>;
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
