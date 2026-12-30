import type { Branch } from "@/domain/branch";

export type { Branch } from "@/domain/branch";

export const defaultBranches: Branch[] = [
  { id: "branch-1", name: "Madrid · Centro", city: "Madrid", code: "MAD", enabled: true, provisioned: true, sort_order: 0 },
  { id: "branch-2", name: "Valencia · Norte", city: "Valencia", code: "VLC", enabled: true, provisioned: true, sort_order: 1 },
  { id: "branch-3", name: "Bilbao · Taller", city: "Bilbao", code: "BIO", enabled: true, provisioned: true, sort_order: 2 },
];

export function branchById(id: string | null | undefined): Branch {
  return defaultBranches.find((branch) => branch.id === id) ?? defaultBranches[0];
}
