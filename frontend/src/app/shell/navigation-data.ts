import { Boxes, Clipboard, LayoutDashboard, RefreshCw, Settings, ShieldCheck, Users, Waypoints } from "lucide-react";
import type { SidebarData } from "@/shared/layout/types";
import BrandMark from "@/shared/layout/brand-mark";
import { useLanguage } from "@/i18n/language";
import { branchById } from "@/app/model/branches";
import type { Branch } from "@/domain/branch";

export function DynamicSidebarData(configuredBranch?: Branch): SidebarData {
  const { t } = useLanguage();
  const branch = configuredBranch ?? branchById(new URLSearchParams(window.location.search).get("branch"));
  const branchQuery = `?branch=${branch.id}`;

  return {
    teams: [{ name: t("appName"), logo: BrandMark, plan: branch.name }],
    navGroups: [
      {
        title: t("general"),
        items: [
          { title: t("dashboard"), url: `/admin${branchQuery}`, icon: LayoutDashboard },
        ],
      },
      {
        title: t("operations"),
        items: [
          { title: t("workOrders"), url: `/admin/work-orders${branchQuery}`, icon: Boxes, permission: "work_orders:read" },
          { title: t("inventory"), url: `/admin/inventory${branchQuery}`, icon: Clipboard, permission: "inventory:read" },
          { title: t("sync"), url: `/admin/sync${branchQuery}`, icon: RefreshCw, permission: "sync:run" },
          { title: t("mcpTitle"), url: `/admin/mcp${branchQuery}`, icon: Waypoints, permission: "work_orders:read" },
        ],
      },
      {
        title: t("others"),
        items: [
          { title: t("settings"), url: `/admin/settings${branchQuery}`, icon: Settings },
          { title: t("accessControl"), url: `/admin/users${branchQuery}`, icon: ShieldCheck, role: "branch_admin" },
          { title: t("globalIdentities"), url: `/admin/identities${branchQuery}`, icon: Users, role: "branch_admin" },
        ],
      },
    ],
  };
}
