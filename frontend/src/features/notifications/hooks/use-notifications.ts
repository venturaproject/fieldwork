import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { Branch } from "@/domain/branch";
import {
  listNotifications,
  markAllNotificationsRead,
  markNotificationRead,
} from "@/features/notifications/api";

export const notificationsKey = (branchId: string) => ["notifications", branchId] as const;

export function useNotifications(branch: Branch) {
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: notificationsKey(branch.id),
    queryFn: () => listNotifications(branch),
    refetchInterval: 10_000,
  });
  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: notificationsKey(branch.id) });
  const markRead = useMutation({
    mutationFn: (id: number) => markNotificationRead(branch, id),
    onSuccess: invalidate,
  });
  const markAllRead = useMutation({
    mutationFn: () => markAllNotificationsRead(branch),
    onSuccess: invalidate,
  });

  return { ...query, markRead, markAllRead };
}
