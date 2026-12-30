import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarRail,
} from "@/shared/ui/sidebar";
import { NavGroup } from "@/shared/layout/nav-group";
import { TeamSwitcher } from "@/shared/layout/team-switcher";
import { SidebarUserMenu } from "@/app/shell/sidebar-user-menu";
import { DynamicSidebarData } from "@/app/shell/navigation-data";
import type { Session } from "@/features/auth/api";
import type { Branch } from "@/domain/branch";

export function AppSidebar({
  session,
  branch,
  ...props
}: React.ComponentProps<typeof Sidebar> & {
  session: Session;
  branch: Branch;
}) {
  const sidebarData = DynamicSidebarData(branch);
  const navGroups = sidebarData.navGroups
    .map((group) => ({
      ...group,
      items: group.items.filter((item) =>
        (!item.role || session.roles.includes(item.role)) &&
        (!item.permission || (
          Array.isArray(item.permission)
            ? item.permission.some((permission) => session.permissions.includes(permission))
            : session.permissions.includes(item.permission)
        )),
      ),
    }))
    .filter((group) => group.items.length > 0);

  return (
    <Sidebar collapsible="icon" variant="floating" {...props}>
      <SidebarHeader>
        <TeamSwitcher teams={sidebarData.teams} />
      </SidebarHeader>
      <SidebarContent>
        {navGroups.map((group) => <NavGroup key={group.title} {...group} />)}
      </SidebarContent>
      <SidebarFooter>
        <SidebarUserMenu session={session} branch={branch} />
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}
