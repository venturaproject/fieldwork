import { useQuery } from "@tanstack/react-query";
import type { Branch } from "@/domain/branch";
import { centralIsOnline, listWorkOrders } from "@/features/work-orders/api";

export const workOrdersKey = (branchId: string) => ["work-orders", branchId] as const;
export const centralHealthKey = ["central-health"] as const;

export function useWorkOrders(
  branch: Branch,
  options: { enabled?: boolean; refetchInterval?: number | false; staleTime?: number } = {},
) {
  return useQuery({
    queryKey: workOrdersKey(branch.id),
    queryFn: () => listWorkOrders(branch),
    ...options,
  });
}

export function useCentralHealth(options: {
  enabled?: boolean;
  refetchInterval?: number | false;
} = {}) {
  return useQuery({
    queryKey: centralHealthKey,
    queryFn: centralIsOnline,
    retry: false,
    ...options,
  });
}

