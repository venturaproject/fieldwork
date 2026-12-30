import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import type { Branch } from "@/domain/branch";
import { listWorkOrderSyncHistory } from "@/features/work-orders/api";
import { useLanguage } from "@/i18n/language";

export function SyncDecisionHistory({ branch, workOrderId }: { branch: Branch; workOrderId: string }) {
  const { t } = useLanguage();
  const [expanded, setExpanded] = useState(false);
  const history = useQuery({
    queryKey: ["work-order-sync-history", branch.id, workOrderId],
    queryFn: () => listWorkOrderSyncHistory(branch, workOrderId),
    enabled: expanded,
  });

  return (
    <details className="mt-2 text-xs" onToggle={(event) => setExpanded(event.currentTarget.open)}>
      <summary className="cursor-pointer text-muted-foreground">{t("syncDecisionHistory")}</summary>
      <div className="mt-2 space-y-2 border-l pl-3">
        {history.isLoading && <p className="text-muted-foreground">{t("loading")}</p>}
        {history.isError && <p className="text-destructive">{t("syncHistoryFailed")}</p>}
        {history.data?.length === 0 && <p className="text-muted-foreground">{t("syncHistoryEmpty")}</p>}
        {history.data?.map((decision) => (
          <div key={decision.id} className="space-y-1">
            <p className="font-medium">{t("syncDecisionRetried")} · {new Date(decision.decided_at).toLocaleString()}</p>
            <p>{t("syncDecisionBy")}: {decision.actor_email}</p>
            <p>{t("syncDecisionReason")}: {decision.reason}</p>
            <p className="break-all font-mono text-muted-foreground">
              {decision.previous_operation_id} → {decision.replacement_operation_id}
            </p>
          </div>
        ))}
      </div>
    </details>
  );
}
