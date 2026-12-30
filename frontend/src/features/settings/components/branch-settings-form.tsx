import { useEffect, useState } from "react";
import { toast } from "sonner";
import { useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";
import { useBranchSettings } from "@/features/settings/hooks/use-branch-settings";
import type { BranchSetting } from "@/features/settings/model/branch-setting";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";

export function BranchSettingsForm({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const { query, mutation } = useBranchSettings(branch);
  const [draft, setDraft] = useState<BranchSetting | null>(null);

  useEffect(() => {
    const current = query.data?.find((item) => item.id === branch.id);
    setDraft(current ?? branch);
  }, [branch.id, query.data]);

  function update(patch: Partial<BranchSetting>) {
    setDraft((current) => current ? { ...current, ...patch } : current);
  }

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft) return;
    try {
      await mutation.mutateAsync([draft]);
      toast.success(t("branchesSaved"));
    } catch {
      toast.error(t("branchesSaveFailed"));
    }
  }

  if (query.isError) return <p role="alert" className="text-sm text-destructive">{t("branchesLoadFailed")}</p>;
  if (query.isPending || !draft) return <p className="text-sm text-muted-foreground">{t("loading")}</p>;

  return (
    <form onSubmit={submit} className="space-y-5">
      <p className="text-sm text-muted-foreground">{t("branchAdminScopeHint")}</p>
      <div className="space-y-2">
        <Label htmlFor={`branch-name-${branch.id}`}>{t("branchName")}</Label>
        <Input
          id={`branch-name-${branch.id}`}
          value={draft.name}
          required
          onChange={(event) => update({ name: event.target.value })}
        />
      </div>
      <div className="grid gap-3 sm:grid-cols-[1fr_8rem]">
        <div className="space-y-2">
          <Label htmlFor={`branch-city-${branch.id}`}>{t("city")}</Label>
          <Input
            id={`branch-city-${branch.id}`}
            value={draft.city}
            required
            onChange={(event) => update({ city: event.target.value })}
          />
        </div>
        <div className="space-y-2">
          <Label htmlFor={`branch-code-${branch.id}`}>{t("branchCode")}</Label>
          <Input
            id={`branch-code-${branch.id}`}
            value={draft.code}
            required
            maxLength={8}
            onChange={(event) => update({ code: event.target.value.toUpperCase() })}
          />
        </div>
      </div>
      <div className="flex items-center gap-3">
        <Checkbox
          id={`branch-enabled-${branch.id}`}
          checked={draft.enabled}
          disabled={!draft.provisioned}
          onCheckedChange={(checked) => update({ enabled: checked === true })}
        />
        <Label htmlFor={`branch-enabled-${branch.id}`} className="font-normal">{t("branchEnabled")}</Label>
      </div>
      {!draft.provisioned && <p className="text-xs text-muted-foreground">{t("branchAwaitingAgent")}</p>}
      <Button type="submit" disabled={mutation.isPending}>
        {mutation.isPending ? t("saving") : t("saveChanges")}
      </Button>
    </form>
  );
}
