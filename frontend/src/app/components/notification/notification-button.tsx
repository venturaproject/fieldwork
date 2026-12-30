import { useState } from "react";
import { Bell } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { useLanguage } from "@/i18n/language";
import NotificationSlideout from "@/app/components/notification/notification-slideout";
import { useNotifications } from "@/features/notifications/hooks/use-notifications";
import type { Branch } from "@/domain/branch";

export default function NotificationButton({ branch }: { branch: Branch }) {
  const [isOpen, setIsOpen] = useState(false);
  const { t } = useLanguage();
  const notifications = useNotifications(branch);
  const unreadCount = notifications.data?.unread_count ?? 0;

  return (
    <>
      <Button
        variant="ghost"
        size="icon"
        onClick={() => setIsOpen((open) => !open)}
        className="relative"
        aria-label={unreadCount ? `${t("notifications")}: ${unreadCount} ${t("unreadNotifications")}` : t("notifications")}
      >
        <Bell className="size-5" />
        {unreadCount > 0 && (
          <span className="absolute -right-1 -top-1 flex min-h-5 min-w-5 items-center justify-center rounded-full bg-destructive px-1 text-[10px] font-semibold text-destructive-foreground">
            {unreadCount > 99 ? "99+" : unreadCount}
          </span>
        )}
      </Button>
      <NotificationSlideout
        isOpen={isOpen}
        onClose={() => setIsOpen(false)}
        branch={branch}
      />
    </>
  );
}
