import { describe, expect, it } from "vitest";
import { summarizeWorkOrders, type WorkOrder } from "@/domain/work-order";

describe("summarizeWorkOrders", () => {
  it("counts total, pending, and confirmed orders", () => {
    const orders: WorkOrder[] = [
      { id: "1", branch_id: "branch-1", description: "Pending", sync_status: "pending", sync_error: null, sync_attempts: 0, sync_created_at: "", sync_last_attempt_at: null },
      { id: "2", branch_id: "branch-1", description: "Confirmed", sync_status: "confirmed", sync_error: null, sync_attempts: 1, sync_created_at: "", sync_last_attempt_at: "" },
      { id: "3", branch_id: "branch-2", description: "Rejected", sync_status: "rejected", sync_error: "Unsupported operation", sync_attempts: 1, sync_created_at: "", sync_last_attempt_at: "" },
    ];

    expect(summarizeWorkOrders(orders)).toEqual({ total: 3, pending: 1, confirmed: 1, rejected: 1 });
  });

  it("returns zero counts for an empty list", () => {
    expect(summarizeWorkOrders([])).toEqual({ total: 0, pending: 0, confirmed: 0, rejected: 0 });
  });
});
