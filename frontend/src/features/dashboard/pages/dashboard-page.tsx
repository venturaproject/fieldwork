import { Link } from "react-router-dom";
import {
  ArrowRight,
  BriefcaseBusiness,
  CheckCircle2,
  Clock3,
  Plus,
  Wifi,
  WifiOff,
} from "lucide-react";
import { MetricStatCard } from "@/shared/components/metric-stat-card";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";
import { summarizeWorkOrders, type WorkOrder } from "@/domain/work-order";
import type { BranchRuntimeStatus } from "@/domain/branch-runtime-status";

export default function DashboardPage({
  branch,
  orders,
  ordersPending,
  ordersError,
  centralOnline,
  branchStatuses,
  branchStatusesPending,
}: {
  branch: Branch;
  orders: WorkOrder[];
  ordersPending: boolean;
  ordersError?: string;
  centralOnline?: boolean;
  branchStatuses: BranchRuntimeStatus[];
  branchStatusesPending: boolean;
}) {
  const { t, language } = useLanguage();
  const rows = orders;
  const summary = summarizeWorkOrders(rows);
  const stats = [
    { title: t("totalOrders"), value: ordersPending ? "—" : summary.total, subtitle: t("registeredAtBranch"), icon: BriefcaseBusiness, color: "#6366f1" },
    { title: t("pending"), value: ordersPending ? "—" : summary.pending, subtitle: t("localQueue"), icon: Clock3, color: "#f59e0b" },
    { title: t("confirmed"), value: ordersPending ? "—" : summary.confirmed, subtitle: t("persistedCentral"), icon: CheckCircle2, color: "#10b981" },
    { title: t("branch"), value: branch.code, subtitle: branch.name, icon: BriefcaseBusiness, color: "#3b82f6" },
  ];

  return (
    <main className="space-y-4">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">{t("dashboard")}</h1>
          <p className="mt-1 text-sm text-muted-foreground">{t("overview")} · {branch.name}</p>
        </div>
        <Button asChild>
          <Link to={`/admin/work-orders?branch=${branch.id}`}>
            <Plus className="size-4" />{t("newOrder")}
          </Link>
        </Button>
      </div>

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {stats.map((stat, index) => (
          <MetricStatCard
            key={stat.title}
            title={stat.title}
            value={stat.value}
            subtitle={stat.subtitle}
            icon={stat.icon}
            sparklineColor={stat.color}
            sparklineData={index === 0 ? [1, 2, rows.length, rows.length + 1] : [1, 1, index + 2, index + 1]}
            tooltip={stat.subtitle}
          />
        ))}
      </div>

      <div className="grid gap-4 lg:grid-cols-7">
        <Card className="lg:col-span-4">
          <CardHeader className="flex flex-row items-center justify-between space-y-0">
            <div>
              <CardTitle>{t("recent")}</CardTitle>
              <CardDescription>{t("recentHint")}</CardDescription>
            </div>
            <Button asChild variant="outline" size="sm">
              <Link to={`/admin/work-orders?branch=${branch.id}`}>{t("allOrders")}<ArrowRight className="ml-2 size-4" /></Link>
            </Button>
          </CardHeader>
          <CardContent className="space-y-1">
            {ordersError ? (
              <p className="text-sm text-destructive">{t("workOrdersLoadFailed")}</p>
            ) : ordersPending ? (
              <div className="space-y-3 py-2">{[0, 1, 2].map((item) => <div key={item} className="h-10 animate-pulse rounded bg-muted/40" />)}</div>
            ) : rows.length ? (
              rows.slice(0, 6).map((order) => (
                <WorkOrderRow key={order.id} description={order.description} id={order.id} status={order.sync_status} syncError={order.sync_error} />
              ))
            ) : (
              <p className="py-8 text-center text-sm text-muted-foreground">{t("noData")}</p>
            )}
          </CardContent>
        </Card>

        <Card className="lg:col-span-3">
          <CardHeader>
            <CardTitle>{t("operationalStatus")}</CardTitle>
            <CardDescription>{t("distributedConnectivity")}</CardDescription>
          </CardHeader>
          <CardContent className="space-y-5">
            <div className="flex items-center gap-3">
              <span className="grid size-9 place-items-center rounded-md bg-muted"><BriefcaseBusiness className="size-4 text-muted-foreground" /></span>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{t("localAgent")}</p>
                <p className="text-xs text-muted-foreground">{t("localAgentHint")} · {branch.code}</p>
              </div>
              <span className="size-2 rounded-full bg-emerald-500" />
              <span className="text-xs font-medium text-emerald-700 dark:text-emerald-400">{t("active")}</span>
            </div>
            <div className="flex items-center gap-3">
              <span className="grid size-9 place-items-center rounded-md bg-muted"><Wifi className="size-4 text-muted-foreground" /></span>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{t("centralService")}</p>
                <p className="text-xs text-muted-foreground">{t("centralDatabase")}</p>
              </div>
              <span className={`size-2 rounded-full ${centralOnline ? "bg-emerald-500" : "bg-destructive"}`} />
              <span className="text-xs font-medium">{centralOnline ? t("statusOnline") : t("statusOffline")}</span>
            </div>
            <div className="flex items-start gap-2 rounded-md border bg-muted/30 p-3 text-xs leading-relaxed text-muted-foreground">
              <span className="mt-0.5 size-1.5 shrink-0 rounded-full bg-amber-500" />
              {t("offlineExplanation")}
            </div>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>{t("branchFleet")}</CardTitle>
          <CardDescription>{t("branchFleetHint")}</CardDescription>
        </CardHeader>
        <CardContent>
          {branchStatusesPending ? (
            <div className="h-16 animate-pulse rounded bg-muted/40" />
          ) : branchStatuses.length ? (
            <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
              {branchStatuses.map((status) => (
                <div key={status.id} className="rounded-lg border p-3">
                  <div className="flex items-start gap-3">
                    <span className={`grid size-9 shrink-0 place-items-center rounded-md ${status.online ? "bg-emerald-500/10 text-emerald-700" : "bg-destructive/10 text-destructive"}`}>
                      {status.online ? <Wifi className="size-4" /> : <WifiOff className="size-4" />}
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-medium">{status.name}</p>
                      <p className="text-xs text-muted-foreground">{status.city} · {status.code}</p>
                    </div>
                    <span className={`rounded-full px-2 py-1 text-[10px] font-medium ${status.online ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-400" : "bg-destructive/10 text-destructive"}`}>
                      {status.online ? t("branchOnline") : t("branchOffline")}
                    </span>
                  </div>
                  <div className="mt-3 grid grid-cols-2 gap-2 text-xs">
                    <div className="rounded bg-muted/40 px-2 py-1.5">
                      <span className="text-muted-foreground">{t("pending")}</span>
                      <strong className="ml-2">{status.pending_count}</strong>
                    </div>
                    <div className={`rounded px-2 py-1.5 ${status.rejected_count ? "bg-destructive/10 text-destructive" : "bg-muted/40"}`}>
                      <span>{t("rejectedSingular")}</span>
                      <strong className="ml-2">{status.rejected_count}</strong>
                    </div>
                  </div>
                  <div className="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-[11px] text-muted-foreground">
                    <span>{t("lastSeen")}: {formatTimestamp(status.last_seen_at, language, t("never"))}</span>
                    <span>{t("lastSync")}: {formatTimestamp(status.last_sync_at, language, t("never"))}</span>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <p className="text-sm text-muted-foreground">{t("branchFleetUnavailable")}</p>
          )}
        </CardContent>
      </Card>
    </main>
  );
}

function formatTimestamp(value: string | null, language: string, fallback: string) {
  if (!value) return fallback;
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? fallback
    : new Intl.DateTimeFormat(language, { dateStyle: "short", timeStyle: "short" }).format(date);
}

export function WorkOrderRow({ description, id, status, syncError }: { description: string; id: string; status: string; syncError: string | null }) {
  const { t } = useLanguage();
  const confirmed = status === "confirmed";
  const rejected = status === "rejected";
  return (
    <div className="flex items-start justify-between gap-4 border-b py-3 last:border-0">
      <div className="min-w-0">
        <p className="truncate text-sm font-medium">{description}</p>
        <p className="mt-1 truncate font-mono text-xs text-muted-foreground">{id.slice(0, 8)}</p>
      </div>
      <div className="grid justify-items-end gap-1">
        <span className={`shrink-0 rounded-full px-2 py-1 text-xs font-medium ${confirmed ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-400" : rejected ? "bg-destructive/10 text-destructive" : "bg-amber-500/10 text-amber-700 dark:text-amber-400"}`}>
          {confirmed ? t("confirmedSingular") : rejected ? t("rejectedSingular") : t("pendingSingular")}
        </span>
        {syncError && <span className="max-w-36 text-right text-xs text-destructive" title={syncError}>{syncError}</span>}
      </div>
    </div>
  );
}
