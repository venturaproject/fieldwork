import { useQuery } from "@tanstack/react-query";
import type { Branch } from "@/domain/branch";

export const enabledBranchQueryKey = ["branches", "enabled"] as const;

async function fetchEnabledBranches(): Promise<Branch[]> {
  const response = await fetch("/central/api/v1/branches");
  if (!response.ok) throw new Error("Could not load available branches.");
  return response.json() as Promise<Branch[]>;
}

export function useEnabledBranches() {
  return useQuery({
    queryKey: enabledBranchQueryKey,
    queryFn: fetchEnabledBranches,
    staleTime: 30_000,
    retry: false,
  });
}
