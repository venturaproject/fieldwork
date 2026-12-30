import { useQuery } from "@tanstack/react-query";
import { listBranchRuntimeStatus } from "@/features/work-orders/api";

export function useBranchRuntimeStatus(options: {
  enabled?: boolean;
  refetchInterval?: number | false;
} = {}) {
  return useQuery({
    queryKey: ["branch-runtime-status"],
    queryFn: listBranchRuntimeStatus,
    retry: false,
    ...options,
  });
}
