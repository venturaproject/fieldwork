export type WorkOrder = {
  id: string;
  branch_id: string;
  description: string;
  sync_status: "pending" | "sending" | "confirmed" | "rejected";
  sync_error: string | null;
  sync_attempts: number;
  sync_created_at: string;
  sync_last_attempt_at: string | null;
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
    pending: orders.filter((order) => order.sync_status === "pending" || order.sync_status === "sending").length,
    confirmed: orders.filter((order) => order.sync_status === "confirmed").length,
    rejected: orders.filter((order) => order.sync_status === "rejected").length,
  };
}
