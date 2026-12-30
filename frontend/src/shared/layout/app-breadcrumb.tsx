import { Link, useLocation, useSearchParams } from "react-router-dom";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/shared/ui/breadcrumb";
import { useLanguage } from "@/i18n/language";

export function AppBreadcrumb() {
  const { pathname } = useLocation();
  const [params] = useSearchParams();
  const { t } = useLanguage();
  const branchQuery = params.get("branch") ? `?branch=${params.get("branch")}` : "";
  const current = pathname.endsWith("/work-orders")
    ? t("workOrders")
    : pathname.endsWith("/sync") ? t("sync")
      : pathname.endsWith("/profile") ? t("profile")
        : pathname.endsWith("/account") || pathname.endsWith("/settings") ? t("settings")
          : pathname.endsWith("/settings/appearance") ? t("appearance")
            : pathname.endsWith("/settings/display") ? t("display")
          : pathname.endsWith("/users") ? t("users")
            : pathname.endsWith("/roles") ? t("roles")
              : pathname.endsWith("/permissions") ? t("permissions")
          : t("dashboard");
  return (
    <Breadcrumb className="min-w-0">
      <BreadcrumbList className="flex-nowrap overflow-hidden text-sm">
        <BreadcrumbItem>
          <BreadcrumbLink asChild><Link to={`/admin${branchQuery}`}>{t("appName")}</Link></BreadcrumbLink>
        </BreadcrumbItem>
        <BreadcrumbSeparator />
        <BreadcrumbItem className="min-w-0">
          <BreadcrumbPage className="truncate font-medium">{current}</BreadcrumbPage>
        </BreadcrumbItem>
      </BreadcrumbList>
    </Breadcrumb>
  );
}
