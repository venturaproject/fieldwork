import { Link } from "react-router-dom";
import { AlertTriangle, Bell, CloudOff, RefreshCw, X } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { Card, CardContent } from "@/shared/ui/card";
import { ScrollArea } from "@/shared/ui/scroll-area";
import { useLanguage } from "@/i18n/language";
import { useCentralHealth, useWorkOrders } from "@/features/work-orders/hooks/use-work-orders";
import { useNotifications } from "@/features/notifications/hooks/use-notifications";
import type { Notification } from "@/features/notifications/api";
import type { Branch } from "@/domain/branch";

export default function NotificationSlideout({
  isOpen,
  onClose,
  branch,
}: {
  isOpen: boolean;
  onClose: () => void;
  branch: Branch;
}) {
  const { t } = useLanguage();
  const central = useCentralHealth({ enabled: isOpen });
  const orders = useWorkOrders(branch, { enabled: isOpen });
  const notifications = useNotifications(branch);
  const pendingCount = orders.data?.filter((item) => item.sync_status === "pending").length ?? 0;

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 overflow-hidden">
      <button
        type="button"
        aria-label={t("close")}
        className="absolute inset-0 bg-black/50 backdrop-blur-sm transition-opacity"
        onClick={onClose}
      />
      <aside className="absolute right-0 top-0 h-full w-full max-w-sm bg-background shadow-xl">
        <div className="flex h-full flex-col">
          <div className="flex items-center justify-between border-b p-4">
            <div className="flex items-center gap-3">
              <h2 className="text-lg font-semibold">{t("notifications")}</h2>
              {notifications.data && notifications.data.unread_count > 0 && (
                <span className="rounded-full bg-primary/10 px-2 py-0.5 text-xs font-medium text-primary">
                  {notifications.data.unread_count}
                </span>
              )}
            </div>
            <div className="flex items-center gap-1">
              {notifications.data?.unread_count ? (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={notifications.markAllRead.isPending}
                  onClick={() => notifications.markAllRead.mutate()}
                >
                  {t("markAllRead")}
                </Button>
              ) : null}
              <Button variant="ghost" size="icon" onClick={onClose} aria-label={t("close")}>
                <X className="size-5" />
              </Button>
            </div>
          </div>
          <ScrollArea className="flex-1 p-4">
            <div className="space-y-3">
              {!central.data && (
                <div className="flex items-start gap-3 rounded-lg border p-3">
                  <CloudOff className="mt-0.5 size-4 shrink-0 text-amber-600" />
                  <div>
                    <p className="text-sm font-medium">{t("centralOfflineNotice")}</p>
                    <p className="mt-1 text-xs text-muted-foreground">{t("centralOfflineBody")}</p>
                  </div>
                </div>
              )}
              {pendingCount > 0 && (
                <div className="flex items-start gap-3 rounded-lg border p-3">
                  <RefreshCw className="mt-0.5 size-4 shrink-0 text-amber-600" />
                  <div>
                    <p className="text-sm font-medium">{t("pendingNotice")}</p>
                    <p className="mt-1 text-xs text-muted-foreground">{t("pendingBody")}</p>
                  </div>
                </div>
              )}
              {notifications.isError && (
                <p role="alert" className="text-sm text-destructive">{t("notificationsLoadFailed")}</p>
              )}
              {notifications.isPending ? (
                <div className="space-y-3">
                  {[0, 1].map((item) => <div key={item} className="h-20 animate-pulse rounded-lg bg-muted/40" />)}
                </div>
              ) : notifications.data?.items.length ? (
                notifications.data.items.map((item) => (
                  <NotificationItem
                    key={item.id}
                    item={item}
                    onRead={() => {
                      if (item.read_at === null) notifications.markRead.mutate(item.id);
                    }}
                    t={t}
                  />
                ))
              ) : (
                <div className="rounded-lg border border-dashed p-6 text-center">
                  <Bell className="mx-auto size-5 text-muted-foreground" />
                  <p className="mt-2 text-sm font-medium">{t("noNotifications")}</p>
                </div>
              )}
            </div>
          </ScrollArea>
          <div className="border-t p-3">
            <Button asChild variant="outline" className="w-full" onClick={onClose}>
              <Link to={`/admin/work-orders?branch=${branch.id}`}>{t("viewWorkOrders")}</Link>
            </Button>
          </div>
        </div>
      </aside>
    </div>
  );
}

function NotificationItem({
  item,
  onRead,
  t,
}: {
  item: Notification;
  onRead: () => void;
  t: (key: string) => string;
}) {
  const isRejected = item.event_type === "work_order.sync_rejected";
  const title = item.event_type === "demo.sample"
    ? t("demoNotificationTitle")
    : isRejected
      ? t("syncRejectedNotificationTitle")
      : t("notificationUpdateTitle");
  const detail = item.event_type === "demo.sample"
    ? t("demoNotificationBody")
    : item.detail || t("notificationUpdateBody");
  const Icon = isRejected ? AlertTriangle : Bell;

  return (
    <Card
      className={`overflow-hidden rounded-xl shadow-sm transition-colors ${
        item.read_at
          ? "bg-card"
          : isRejected
            ? "border-destructive/25 bg-destructive/[0.035]"
            : "border-primary/20 bg-primary/[0.025]"
      }`}
    >
      <button
        type="button"
        onClick={onRead}
        className="w-full text-left outline-none transition-colors hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
        aria-label={`${title}${item.read_at ? "" : `, ${t("unreadNotification")}`}`}
      >
        <CardContent className="p-4">
          <span className="flex items-start gap-3">
            <span className={`flex size-10 shrink-0 items-center justify-center rounded-xl ${
              isRejected
                ? "bg-destructive/10 text-destructive"
                : "bg-primary/10 text-primary"
            }`}>
              <Icon className="size-5" />
            </span>
            <span className="min-w-0 flex-1">
              <span className="flex items-start justify-between gap-2">
                <span className="text-sm font-semibold leading-5">{title}</span>
                {!item.read_at && (
                  <span className="shrink-0 rounded-full bg-primary/10 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-primary">
                    {t("newNotification")}
                  </span>
                )}
              </span>
              <span className="mt-1.5 block text-sm leading-5 text-muted-foreground">{detail}</span>
              <span className="mt-3 flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
                {item.work_order_id ? (
                  <span className="inline-flex items-center rounded-md bg-muted px-2 py-1 font-mono text-[11px] text-muted-foreground">
                    {t("workOrder")} · {item.work_order_id.slice(0, 8)}
                  </span>
                ) : <span />}
                <span className="text-[11px] tabular-nums text-muted-foreground">
                  {new Date(`${item.created_at.replace(" ", "T")}Z`).toLocaleString()}
                </span>
              </span>
            </span>
          </span>
        </CardContent>
      </button>
    </Card>
  );
}
