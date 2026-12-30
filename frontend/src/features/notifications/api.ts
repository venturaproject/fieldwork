import type { Branch } from "@/domain/branch";

export type Notification = {
  id: number;
  event_type: string;
  work_order_id: string | null;
  detail: string | null;
  created_at: string;
  read_at: string | null;
};

export type NotificationList = {
  items: Notification[];
  unread_count: number;
};

const endpoint = (branch: Branch, path: string) => `/agent/${branch.id}/api/v1/notifications${path}`;

async function ensureOk(response: Response, fallback: string) {
  if (!response.ok) {
    if (response.status === 401) throw new Error("Your session has expired. Sign in again.");
    throw new Error(fallback);
  }
  return response;
}

export async function listNotifications(branch: Branch): Promise<NotificationList> {
  const response = await ensureOk(
    await fetch(endpoint(branch, "?limit=50")),
    "Could not load notifications.",
  );
  return response.json() as Promise<NotificationList>;
}

export async function markNotificationRead(branch: Branch, id: number): Promise<void> {
  await ensureOk(
    await fetch(endpoint(branch, `/${id}/read`), { method: "POST" }),
    "Could not mark notification as read.",
  );
}

export async function markAllNotificationsRead(branch: Branch): Promise<void> {
  await ensureOk(
    await fetch(endpoint(branch, "/read-all"), { method: "POST" }),
    "Could not mark notifications as read.",
  );
}
