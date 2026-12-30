export type WorkOrder = {
  id: string;
  branch_id: string;
  description: string;
  sync_status: "pending" | "confirmed" | "rejected";
  sync_error: string | null;
};

export type WorkOrderSummary = {
  total: number;
  pending: number;
  confirmed: number;
  rejected: number;
};

export function summarizeWorkOrders(orders: readonly WorkOrder[]): WorkOrderSummary {
  return {
    total: orders.length,
    pending: orders.filter((order) => order.sync_status === "pending").length,
    confirmed: orders.filter((order) => order.sync_status === "confirmed").length,
    rejected: orders.filter((order) => order.sync_status === "rejected").length,
  };
}
