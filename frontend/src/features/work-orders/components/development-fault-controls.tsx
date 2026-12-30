import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CloudOff, RotateCcw, Timer } from "lucide-react";
import { toast } from "sonner";
import {
  addDevelopmentLatency,
  disconnectDevelopmentBranches,
  listDevelopmentFaults,
  restoreDevelopmentConnection,
} from "@/features/work-orders/api";
import { useLanguage } from "@/i18n/language";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { Input } from "@/shared/ui/input";

const faultsKey = ["development-network-faults"] as const;
const enabled = import.meta.env.VITE_FIELDWORK_FAULTS_ENABLED === "true";

export function DevelopmentFaultControls() {
  const { t } = useLanguage();
  const queryClient = useQueryClient();
  const [latency, setLatency] = useState("500");
  const faults = useQuery({
    queryKey: faultsKey,
    queryFn: listDevelopmentFaults,
    enabled,
    refetchInterval: enabled ? 2_000 : false,
    retry: false,
  });
  const update = useMutation({
    mutationFn: (action: "disconnect" | "latency" | "restore") => {
      if (action === "disconnect") return disconnectDevelopmentBranches();
      if (action === "latency") return addDevelopmentLatency(Number(latency));
      return restoreDevelopmentConnection();
    },
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: faultsKey });
      toast.success(t("faultApplied"));
    },
    onError: () => toast.error(t("faultFailed")),
  });

  if (!enabled) return null;
  const active = faults.data ?? [];
  const disconnected = active.some((toxic) => toxic.name.startsWith("fieldwork-disconnect"));
  const latencyActive = active.find((toxic) => toxic.name === "fieldwork-latency-down")?.attributes.latency;
  const busy = update.isPending || faults.isPending;

  return (
    <Card className="border-amber-500/40">
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <CloudOff className="size-4 text-amber-600" />
          {t("faultPanelTitle")}
        </CardTitle>
        <CardDescription>{t("faultPanelHint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <p role="status" className="text-sm font-medium">
          {faults.isError
            ? t("faultControlsUnavailable")
            : disconnected
              ? t("faultDisconnected")
              : latencyActive
                ? `${t("faultLatencyActive")}: ${latencyActive} ms`
                : t("faultConnectionNormal")}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="destructive"
            disabled={busy || disconnected}
            onClick={() => update.mutate("disconnect")}
          >
            <CloudOff className="mr-2 size-4" />{t("faultDisconnect")}
          </Button>
          <div className="flex items-center gap-2">
            <Input
              aria-label={t("faultLatencyInput")}
              className="w-28"
              type="number"
              min="1"
              max="5000"
              step="100"
              value={latency}
              onChange={(event) => setLatency(event.target.value)}
            />
            <Button
              variant="outline"
              disabled={busy || disconnected || Number(latency) <= 0 || Number(latency) > 5000}
              onClick={() => update.mutate("latency")}
            >
              <Timer className="mr-2 size-4" />{t("faultAddLatency")}
            </Button>
          </div>
          <Button
            variant="secondary"
            disabled={busy || (!disconnected && !latencyActive)}
            onClick={() => update.mutate("restore")}
          >
            <RotateCcw className="mr-2 size-4" />{t("faultRestore")}
          </Button>
        </div>
        <p className="text-xs text-muted-foreground">{t("faultDevOnlyWarning")}</p>
      </CardContent>
    </Card>
  );
}
