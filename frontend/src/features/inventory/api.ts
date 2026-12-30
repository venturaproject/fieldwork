import type { Branch } from "@/domain/branch";

export type InventoryItem = {
  id: string;
  name: string;
  unit: string;
  quota: number;
  consumed: number;
  pending: number;
  available: number;
  over_quota: boolean;
};

const endpoint = (branch: Branch) => `/agent/${branch.id}/api/v1/inventory`;

export async function listInventory(branch: Branch): Promise<InventoryItem[]> {
  const response = await fetch(endpoint(branch));
  if (!response.ok) throw new Error("No se pudo cargar el stock local.");
  return response.json() as Promise<InventoryItem[]>;
}

export async function consumeInventory(
  branch: Branch,
  itemId: string,
  quantity: number,
): Promise<void> {
  const response = await fetch(endpoint(branch), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ item_id: itemId, quantity }),
  });
  if (!response.ok) {
    const detail = await response.text();
    throw new Error(detail || "No se pudo registrar el consumo.");
  }
}
