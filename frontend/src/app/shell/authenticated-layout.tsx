import { useEffect } from "react";
import { Navigate, Outlet, useLocation, useNavigate, useOutletContext, useSearchParams } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Activity } from "lucide-react";
import { AppSidebar } from "@/app/shell/app-sidebar";
import { AppBreadcrumb } from "@/shared/layout/app-breadcrumb";
import { Header } from "@/shared/layout/header";
import { LanguageSwitcher } from "@/shared/components/language-switcher";
import NotificationButton from "@/app/components/notification/notification-button";
import { ProfileDropdown } from "@/app/shell/profile-dropdown";
import { Search } from "@/app/components/search";
import { ThemeSwitch } from "@/shared/components/theme-switch";
import { SidebarInset, SidebarProvider } from "@/shared/ui/sidebar";
import { SearchProvider } from "@/app/providers/search-context";
import { useEnabledBranches } from "@/app/hooks/use-enabled-branches";
import { clearAuthorizedBranches, getAuthorizedBranches, getSession, logout, type Session } from "@/features/auth/api";
import { branchById } from "@/app/model/branches";
import type { Branch } from "@/domain/branch";
import { useLanguage } from "@/i18n/language";

export type AdminContext = { branch: Branch; session: Session; authorizedBranches: Branch[] };

export function SessionGate() {
  const [params] = useSearchParams();
  const { t } = useLanguage();
  const branch = branchById(params.get("branch"));
  const session = useQuery({
    queryKey: ["session", branch.id],
    queryFn: () => getSession(branch),
    retry: false,
    staleTime: 30_000,
  });
  const branches = useEnabledBranches();

  if (session.isPending) {
    return (
      <div className="flex min-h-svh items-center justify-center gap-2 text-sm text-muted-foreground">
        <Activity className="size-4 animate-spin" />{t("checkingSession")}
      </div>
    );
  }
  if (session.isError) return <Navigate to={`/login?branch=${branch.id}`} replace />;
  const configuredBranch = branches.data?.find((item) => item.id === branch.id) ?? branch;
  return <AuthenticatedLayout branch={configuredBranch} session={session.data} authorizedBranches={getAuthorizedBranches()} />;
}

export function useAdminContext() {
  return useOutletContext<AdminContext>();
}

function AuthenticatedLayout({ branch, session, authorizedBranches }: AdminContext) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const location = useLocation();
  const { t } = useLanguage();
  const title = location.pathname.endsWith("/work-orders")
    ? t("workOrders")
    : location.pathname.endsWith("/sync") ? t("sync")
      : location.pathname.endsWith("/profile") ? t("profile")
        : location.pathname.endsWith("/account") || location.pathname.endsWith("/settings") ? t("settings")
          : location.pathname.endsWith("/settings/appearance") ? t("appearance")
            : location.pathname.endsWith("/settings/display") ? t("display")
          : location.pathname.endsWith("/users") ? t("users")
            : location.pathname.endsWith("/roles") ? t("roles")
          : location.pathname.endsWith("/permissions") ? t("permissions")
                : location.pathname.endsWith("/identities") ? t("globalIdentities")
          : t("dashboard");
  const signOut = useMutation({
    mutationFn: async () => {
      const branchesToSignOut = authorizedBranches.length ? authorizedBranches : [branch];
      await Promise.allSettled(branchesToSignOut.map((item) => logout(item)));
    },
    onSettled: () => {
      queryClient.removeQueries({ queryKey: ["session"] });
      clearAuthorizedBranches();
      navigate(`/login?branch=${branch.id}`, { replace: true });
    },
  });

  useEffect(() => {
    document.title = `${title} - ${t("appName")}`;
  }, [title, t]);

  return (
    <SearchProvider roles={session.roles} permissions={session.permissions}>
      <SidebarProvider>
        <AppSidebar session={session} branch={branch} />
        <SidebarInset>
          <Header>
            <AppBreadcrumb />
            <div className="ml-auto flex items-center space-x-4">
              <Search />
              <NotificationButton branch={branch} />
              <ThemeSwitch />
              <LanguageSwitcher />
              <ProfileDropdown session={session} onLogout={() => signOut.mutate()} />
            </div>
          </Header>
          <div className="flex-1 px-4 py-6">
            <Outlet context={{ branch, session, authorizedBranches } satisfies AdminContext} />
          </div>
        </SidebarInset>
      </SidebarProvider>
    </SearchProvider>
  );
}
