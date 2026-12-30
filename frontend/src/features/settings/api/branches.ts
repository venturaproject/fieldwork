import type { Branch } from "@/domain/branch";
import type { BranchSettingUpdate } from "@/features/settings/model/branch-setting";

const endpoint = (branch: Branch) => `/agent/${branch.id}/api/v1/admin/branches`;

export async function listBranchSettings(branch: Branch): Promise<Branch[]> {
  const response = await fetch(endpoint(branch));
  if (!response.ok) {
    const message = await response.text().catch(() => "");
    throw new Error(message || `Request failed (${response.status})`);
  }
  return response.json() as Promise<Branch[]>;
}

export async function saveBranchSettings(branch: Branch, settings: BranchSettingUpdate[]): Promise<Branch[]> {
  const response = await fetch(endpoint(branch), {
    method: "PUT",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(settings.map(({ id, name, city, code, enabled, sort_order }) => ({
      id, name, city, code, enabled, sort_order,
    }))),
  });
  if (!response.ok) {
    const message = await response.text().catch(() => "");
    throw new Error(message || `Request failed (${response.status})`);
  }
  return response.json() as Promise<Branch[]>;
}

export async function deleteBranchSetting(branch: Branch, branchId: string): Promise<void> {
  const response = await fetch(`${endpoint(branch)}/${branchId}`, { method: "DELETE" });
  if (!response.ok) {
    const message = await response.text().catch(() => "");
    throw new Error(message || `Request failed (${response.status})`);
  }
}
