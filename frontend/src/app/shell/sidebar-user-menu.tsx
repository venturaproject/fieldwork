import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Bell, ChevronUp, Settings, User } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { SidebarMenu, SidebarMenuButton, SidebarMenuItem } from "@/shared/ui/sidebar";
import { Avatar, AvatarFallback, AvatarImage } from "@/shared/ui/avatar";
import { Badge } from "@/shared/ui/badge";
import NotificationSlideout from "@/app/components/notification/notification-slideout";
import type { Session } from "@/features/auth/api";
import type { Branch } from "@/domain/branch";
import { useLanguage } from "@/i18n/language";

export function SidebarUserMenu({
  session,
  branch,
}: {
  session: Session;
  branch: Branch;
}) {
  const navigate = useNavigate();
  const { t } = useLanguage();
  const [notificationsOpen, setNotificationsOpen] = useState(false);
  const initials = session.user.name
    .split(" ")
    .map((part) => part[0] ?? "")
    .join("")
    .substring(0, 2)
    .toUpperCase();

  return (
    <>
      <SidebarMenu>
        <SidebarMenuItem>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <SidebarMenuButton size="lg" className="data-[state=open]:bg-sidebar-accent">
                <Avatar className="size-8 rounded-lg">
                  <AvatarImage src={session.user.avatar ?? undefined} alt={session.user.name} />
                  <AvatarFallback className="rounded-lg">{initials || "U"}</AvatarFallback>
                </Avatar>
                <div className="grid flex-1 text-left text-sm leading-tight">
                  <span className="truncate font-semibold">{session.user.name}</span>
                  <span className="truncate text-xs text-muted-foreground">{session.user.email}</span>
                </div>
                <ChevronUp className="ml-auto size-4" />
              </SidebarMenuButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent
              className="w-(--radix-dropdown-menu-trigger-width) min-w-56 rounded-lg"
              side="top"
              align="end"
              sideOffset={4}
            >
              <DropdownMenuLabel className="p-0 font-normal">
                <div className="flex items-center gap-2 px-1 py-1.5 text-left text-sm">
                  <Avatar className="size-8 rounded-lg">
                    <AvatarImage src={session.user.avatar ?? undefined} alt={session.user.name} />
                    <AvatarFallback className="rounded-lg">{initials || "U"}</AvatarFallback>
                  </Avatar>
                  <div className="grid flex-1 text-left text-sm leading-tight">
                    <span className="truncate font-semibold">{session.user.name}</span>
                    <span className="truncate text-xs text-muted-foreground">{session.user.email}</span>
                  </div>
                </div>
              </DropdownMenuLabel>
              <DropdownMenuSeparator />
              <DropdownMenuGroup>
                <DropdownMenuItem
                  className="cursor-pointer"
                  onSelect={() => navigate(`/admin/profile?branch=${branch.id}`)}
                >
                  <User className="mr-2 size-4" />{t("profile")}
                </DropdownMenuItem>
                <DropdownMenuItem
                  className="cursor-pointer"
                  onSelect={() => navigate(`/admin/account?branch=${branch.id}`)}
                >
                  <Settings className="mr-2 size-4" />{t("account")}
                </DropdownMenuItem>
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
              <DropdownMenuItem className="cursor-pointer" onSelect={() => setNotificationsOpen(true)}>
                <span className="flex w-full items-center justify-between">
                  <span className="flex items-center"><Bell className="mr-2 size-4" />{t("notifications")}</span>
                  <Badge variant="secondary" className="ml-2 flex size-5 items-center justify-center p-0">!</Badge>
                </span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </SidebarMenuItem>
      </SidebarMenu>
      <NotificationSlideout
        isOpen={notificationsOpen}
        onClose={() => setNotificationsOpen(false)}
        branch={branch}
      />
    </>
  );
}
