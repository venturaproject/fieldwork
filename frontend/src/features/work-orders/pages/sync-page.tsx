import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import { Activity, AlertTriangle, CheckCircle2, Cloud, CloudOff, RefreshCw, Sparkles } from "lucide-react";
import { MetricStatCard } from "@/shared/components/metric-stat-card";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { generateSyncInsight, recoveryHintKey, retryWorkOrder, syncBranch } from "@/features/work-orders/api";
import { useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";
import { useCentralHealth, useWorkOrders, workOrdersKey } from "@/features/work-orders/hooks/use-work-orders";
import { DevelopmentFaultControls } from "@/features/work-orders/components/development-fault-controls";
import { SyncDecisionHistory } from "@/features/work-orders/components/sync-decision-history";
import { Input } from "@/shared/ui/input";

export default function SyncPage({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const queryClient = useQueryClient();
  const [resolutionReasons, setResolutionReasons] = useState<Record<string, string>>({});
  const orders = useWorkOrders(branch, { refetchInterval: 3_000 });
  const central = useCentralHealth({ refetchInterval: 5_000 });
  const sync = useMutation({
    mutationFn: () => syncBranch(branch),
    onSuccess: async (confirmedCount) => {
      toast.success(`${t("syncToastSuccess")}${confirmedCount > 0 ? ` (${confirmedCount})` : ""}`);
      await queryClient.invalidateQueries({ queryKey: workOrdersKey(branch.id) });
    },
    onError: () => toast.error(t("syncToastFailed")),
  });
  const retry = useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => retryWorkOrder(branch, id, reason),
    onSuccess: async () => {
      toast.success(t("workOrderRetryQueued"));
      await queryClient.invalidateQueries({ queryKey: workOrdersKey(branch.id) });
    },
    onError: () => toast.error(t("workOrderRetryFailed")),
  });
  const insight = useMutation({
    mutationFn: () => generateSyncInsight(branch),
    onError: () => toast.error(t("syncInsightFailed")),
  });
  const pending = orders.data?.filter((item) => item.sync_status === "pending" || item.sync_status === "sending").length ?? 0;
  const confirmed = orders.data?.filter((item) => item.sync_status === "confirmed").length ?? 0;
  const rejected = orders.data?.filter((item) => item.sync_status === "rejected").length ?? 0;
  const cards = [
    { title: t("pending"), value: orders.isPending ? "—" : pending, subtitle: t("pendingBody"), icon: Activity, color: "#f59e0b", data: [pending, pending, pending, pending] },
    { title: t("confirmed"), value: orders.isPending ? "—" : confirmed, subtitle: t("confirmedBody"), icon: CheckCircle2, color: "#10b981", data: [confirmed, confirmed, confirmed, confirmed] },
    { title: t("rejectedSingular"), value: orders.isPending ? "—" : rejected, subtitle: t("rejectedSyncHint"), icon: AlertTriangle, color: "#ef4444", data: [rejected, rejected, rejected, rejected] },
    { title: t("centralStatus"), value: central.isPending ? "—" : central.data ? t("online") : t("offline"), subtitle: central.data ? t("centralOnlineBody") : t("centralOfflineBody"), icon: central.data ? Cloud : CloudOff, color: central.data ? "#10b981" : "#ef4444", data: [Number(Boolean(central.data)), Number(Boolean(central.data)), Number(Boolean(central.data)), Number(Boolean(central.data))] },
  ];

  return (
    <main className="space-y-4">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">{t("sync")}</h1>
          <p className="mt-1 text-sm text-muted-foreground">{t("syncForBranch")} {branch.name}.</p>
        </div>
        <Button onClick={() => sync.mutate()} disabled={sync.isPending || !central.data}>
          <RefreshCw className={`size-4 ${sync.isPending ? "animate-spin" : ""}`} />
          {sync.isPending ? t("syncing") : t("syncButton")}
        </Button>
      </div>
      {sync.isError && <p role="alert" className="text-sm text-destructive">{t("syncRequestFailed")}</p>}

      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {cards.map(({ title, value, subtitle, icon, color, data }) => (
          <MetricStatCard
            key={title}
            title={title}
            value={value}
            subtitle={subtitle}
            icon={icon}
            sparklineColor={color}
            sparklineData={data}
            tooltip={subtitle}
          />
        ))}
      </div>

      <DevelopmentFaultControls />

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            <Sparkles className="size-4" />{t("syncInsightTitle")}
          </CardTitle>
          <CardDescription>{t("syncInsightHint")}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <Button
            variant="outline"
            onClick={() => insight.mutate()}
            disabled={insight.isPending}
          >
            <Sparkles className={`mr-2 size-4 ${insight.isPending ? "animate-pulse" : ""}`} />
            {insight.isPending ? t("syncInsightLoading") : t("syncInsightButton")}
          </Button>
          {insight.isError && <p role="alert" className="text-sm text-destructive">{t("syncInsightFailed")}</p>}
          {insight.data && (
            <div className="rounded-md border bg-muted/30 p-3">
              <p className="whitespace-pre-wrap text-sm">{insight.data.summary}</p>
              <p className="mt-2 text-xs text-muted-foreground">
                {t("syncInsightModel")}: {insight.data.provider} · {insight.data.model}
              </p>
              <p className="mt-1 text-xs text-muted-foreground">{t("syncInsightReview")}</p>
            </div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("howRecovery")}</CardTitle>
          <CardDescription>{t("recoveryHint")}</CardDescription>
        </CardHeader>
        <CardContent className="grid gap-5 md:grid-cols-3">
          {[
            ["01", t("stepSave"), t("stepSaveHint")],
            ["02", t("stepRetry"), t("stepRetryHint")],
            ["03", t("stepConfirm"), t("stepConfirmHint")],
          ].map(([number, title, description]) => (
            <div className="flex items-start gap-3" key={number}>
              <span className="grid size-8 shrink-0 place-items-center rounded-md bg-muted font-mono text-xs text-muted-foreground">{number}</span>
              <div>
                <p className="text-sm font-medium">{title}</p>
                <p className="mt-1 text-xs leading-relaxed text-muted-foreground">{description}</p>
              </div>
            </div>
          ))}
        </CardContent>
      </Card>
      {(orders.data?.length ?? 0) > 0 && (
        <Card>
          <CardHeader>
            <CardTitle>{t("syncTrace")}</CardTitle>
            <CardDescription>{t("syncTraceHint")}</CardDescription>
          </CardHeader>
          <CardContent className="divide-y">
            {orders.data?.map((item) => (
              <div key={item.id} className="flex flex-col gap-3 py-3 sm:flex-row sm:items-center">
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium">{item.description}</p>
                  <p className={`mt-1 text-xs ${item.sync_status === "rejected" ? "text-destructive" : "text-muted-foreground"}`}>
                    {t(`syncStatus${item.sync_status[0].toUpperCase()}${item.sync_status.slice(1)}`)}
                    {item.sync_error ? ` · ${item.sync_error}` : ""}
                  </p>
                  <p className="mt-1 text-xs text-muted-foreground">
                    {`${t("syncAttempts")}: ${item.sync_attempts}`}
                    {` · ${t("syncCreatedAt")}: ${new Date(item.sync_created_at).toLocaleString()}`}
                    {item.sync_last_attempt_at ? ` · ${t("syncLastAttempt")}: ${new Date(item.sync_last_attempt_at).toLocaleString()}` : ""}
                  </p>
                  {item.sync_status === "rejected" && <p className="mt-1 text-xs text-muted-foreground">{t(recoveryHintKey(item.sync_error ?? ""))}</p>}
                  <SyncDecisionHistory branch={branch} workOrderId={item.id} />
                </div>
                {item.sync_status === "rejected" && (
                  <div className="flex items-center gap-2">
                    <Input
                      aria-label={t("syncDecisionReason")}
                      className="w-56"
                      maxLength={500}
                      placeholder={t("syncDecisionReasonPlaceholder")}
                      value={resolutionReasons[item.id] ?? ""}
                      onChange={(event) => setResolutionReasons((current) => ({ ...current, [item.id]: event.target.value }))}
                    />
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={retry.isPending || !(resolutionReasons[item.id] ?? "").trim()}
                      onClick={() => retry.mutate({ id: item.id, reason: (resolutionReasons[item.id] ?? "").trim() })}
                    >
                      <RefreshCw className="mr-2 size-3.5" />{t("retryRejected")}
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </CardContent>
        </Card>
      )}
    </main>
  );
}
