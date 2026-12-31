import { Link, Navigate, Outlet, Route, Routes } from "react-router-dom";
import { SessionGate, useAdminContext } from "@/app/shell/authenticated-layout";
import DashboardPage from "@/features/dashboard/pages/dashboard-page";
import LoginPage from "@/features/auth/pages/login-page";
import SyncPage from "@/features/work-orders/pages/sync-page";
import WorkOrdersPage from "@/features/work-orders/pages/work-orders-page";
import SettingsPage from "@/features/settings/pages/settings-page";
import AccessControlPage from "@/features/access-control/pages/access-control-page";
import GlobalIdentitiesPage from "@/features/access-control/pages/global-identities-page";
import InventoryPage from "@/features/inventory/pages/inventory-page";
import McpPage from "@/features/mcp/pages/mcp-page";
import McpConsentPage from "@/features/mcp/pages/mcp-consent-page";
import { useLanguage } from "@/i18n/language";
import { Button } from "@/shared/ui/button";
import { useEnabledBranches } from "@/app/hooks/use-enabled-branches";
import { defaultBranches } from "@/app/model/branches";
import { useCentralHealth, useWorkOrders } from "@/features/work-orders/hooks/use-work-orders";
import { useBranchRuntimeStatus } from "@/app/hooks/use-branch-runtime-status";

function LoginRoute() {
  const branches = useEnabledBranches();
  return <LoginPage branches={branches.data?.length ? branches.data : defaultBranches} />;
}

function BranchAdminGate() {
  const context = useAdminContext();
  const { branch, session } = context;
  const { t } = useLanguage();
  if (session.roles.includes("branch_admin")) return <Outlet context={context} />;
  return (
    <main className="mx-auto max-w-xl space-y-3 py-16 text-center">
      <h1 className="text-2xl font-semibold">{t("adminOnlyTitle")}</h1>
      <p className="text-sm text-muted-foreground">{t("adminOnlyDescription")}</p>
      <Button asChild variant="outline"><Link to={`/admin?branch=${branch.id}`}>{t("backToDashboard")}</Link></Button>
    </main>
  );
}

function SettingsRoute() {
  const { branch, session, authorizedBranches } = useAdminContext();
  return <SettingsPage branch={branch} session={session} authorizedBranches={authorizedBranches} />;
}

function DashboardRoute() {
  const { branch } = useAdminContext();
  const orders = useWorkOrders(branch, { refetchInterval: 3_000 });
  const central = useCentralHealth({ refetchInterval: 5_000 });
  const runtime = useBranchRuntimeStatus({ refetchInterval: 15_000 });
  return (
    <DashboardPage
      branch={branch}
      orders={orders.data ?? []}
      ordersPending={orders.isPending}
      ordersError={orders.error?.message}
      centralOnline={central.data}
      branchStatuses={runtime.data ?? []}
      branchStatusesPending={runtime.isPending}
    />
  );
}

function WorkOrdersRoute() {
  const { branch } = useAdminContext();
  return <WorkOrdersPage branch={branch} />;
}

function InventoryRoute() {
  const { branch } = useAdminContext();
  return <InventoryPage branch={branch} />;
}

function SyncRoute() {
  const { branch } = useAdminContext();
  return <SyncPage branch={branch} />;
}

function AccessControlRoute() {
  const { branch } = useAdminContext();
  return <AccessControlPage branch={branch} />;
}

function GlobalIdentitiesRoute() {
  const { branch } = useAdminContext();
  return <GlobalIdentitiesPage branch={branch} />;
}

export function AppRoutes() {
  return <Routes>
    <Route path="/login" element={<LoginRoute />} />
    <Route path="/oauth/consent" element={<McpConsentPage />} />
    <Route path="/admin" element={<SessionGate />}>
      <Route index element={<DashboardRoute />} />
      <Route path="work-orders" element={<WorkOrdersRoute />} />
      <Route path="inventory" element={<InventoryRoute />} />
      <Route path="sync" element={<SyncRoute />} />
      <Route path="mcp" element={<McpPageRoute />} />
      <Route path="profile" element={<SettingsRoute />} />
      <Route path="account" element={<SettingsRoute />} />
      <Route path="settings" element={<SettingsRoute />} />
      <Route path="settings/appearance" element={<SettingsRoute />} />
      <Route path="settings/display" element={<SettingsRoute />} />
      <Route element={<BranchAdminGate />}>
        <Route path="settings/application" element={<SettingsRoute />} />
        <Route path="users" element={<AccessControlRoute />} />
        <Route path="roles" element={<AccessControlRoute />} />
        <Route path="permissions" element={<AccessControlRoute />} />
        <Route path="identities" element={<GlobalIdentitiesRoute />} />
      </Route>
    </Route>
    <Route path="/" element={<Navigate to="/admin" replace />} />
    <Route path="*" element={<Navigate to="/admin" replace />} />
  </Routes>;
}

function McpPageRoute() {
  const { branch, session } = useAdminContext();
  const { t } = useLanguage();
  if (!session.permissions.includes("work_orders:read")) {
    return <main className="mx-auto max-w-xl py-16 text-center"><h1 className="text-xl font-semibold">{t("mcpUnavailable")}</h1></main>;
  }
  return <McpPage branch={branch} />;
}
