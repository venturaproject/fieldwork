import type { Branch } from "@/domain/branch";

export type IdentityCacheStatus = {
  last_synced_at: string | null;
  age_seconds: number | null;
  max_age_seconds: number;
};

export async function getIdentityCacheStatus(branch: Branch): Promise<IdentityCacheStatus> {
  const response = await fetch(`/agent/${branch.id}/api/v1/auth/cache-status`, { cache: "no-store" });
  if (!response.ok) throw new Error("Identity cache status is unavailable.");
  return response.json() as Promise<IdentityCacheStatus>;
}
