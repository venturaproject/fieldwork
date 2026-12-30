import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";
import { useBranchSettings } from "@/features/settings/hooks/use-branch-settings";
import type { BranchSetting } from "@/features/settings/model/branch-setting";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

export function BranchSettingsForm({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const { query, mutation, deleteMutation } = useBranchSettings(branch);
  const [draft, setDraft] = useState<BranchSetting[]>([]);
  const [deleteCandidate, setDeleteCandidate] = useState<BranchSetting | null>(null);

  useEffect(() => {
    if (query.data) setDraft(query.data);
  }, [query.data]);

  function updateBranch(id: string, patch: Partial<BranchSetting>) {
    setDraft((current) => current.map((item) => item.id === id ? { ...item, ...patch } : item));
  }

  function addBranch() {
    const nextNumber = draft.reduce((largest, item) => {
      const number = Number(item.id.match(/^branch-(\d+)$/)?.[1] ?? 0);
      return Math.max(largest, number);
    }, 0) + 1;
    setDraft((current) => [
      ...current,
      {
        id: `branch-${nextNumber}`,
        name: "",
        city: "",
        code: "",
        enabled: false,
        provisioned: false,
        sort_order: current.length,
      },
    ]);
  }

  function moveBranch(index: number, offset: -1 | 1) {
    setDraft((current) => {
      const target = index + offset;
      if (target < 0 || target >= current.length) return current;
      const reordered = [...current];
      [reordered[index], reordered[target]] = [reordered[target], reordered[index]];
      return reordered.map((item, sort_order) => ({ ...item, sort_order }));
    });
  }

  async function confirmDelete() {
    if (!deleteCandidate) return;
    try {
      if (query.data?.some((item) => item.id === deleteCandidate.id)) {
        await deleteMutation.mutateAsync(deleteCandidate.id);
      }
      setDraft((current) => current.filter((item) => item.id !== deleteCandidate.id));
      setDeleteCandidate(null);
      toast.success(t("branchDeleted"));
    } catch {
      toast.error(t("branchDeleteFailed"));
    }
  }

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    try {
      await mutation.mutateAsync(draft);
      toast.success(t("branchesSaved"));
    } catch {
      toast.error(t("branchesSaveFailed"));
    }
  }

  if (query.isPending) return <p className="text-sm text-muted-foreground">{t("loading")}</p>;
  if (query.isError) {
    return <p role="alert" className="text-sm text-destructive">{t("branchesLoadFailed")}</p>;
  }

  return (
    <>
    <form onSubmit={submit} className="space-y-8">
      <div className="space-y-4">
        {draft.map((item, index) => (
          <div key={item.id} className="space-y-3 rounded-md border p-4">
            <div className="flex items-center justify-between gap-3">
              <p className="text-sm font-medium">{item.name || t("newBranch")}</p>
              <div className="flex items-center">
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  aria-label={t("moveBranchUp")}
                  onClick={() => moveBranch(index, -1)}
                  disabled={index === 0 || mutation.isPending}
                >
                  <ArrowUp />
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  aria-label={t("moveBranchDown")}
                  onClick={() => moveBranch(index, 1)}
                  disabled={index === draft.length - 1 || mutation.isPending}
                >
                  <ArrowDown />
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  aria-label={t("deleteBranch")}
                  onClick={() => setDeleteCandidate(item)}
                  disabled={mutation.isPending || deleteMutation.isPending}
                >
                  <Trash2 />
                </Button>
              </div>
            </div>
            <div className="space-y-2">
              <Label htmlFor={`branch-name-${item.id}`}>{t("branchName")}</Label>
              <Input
                id={`branch-name-${item.id}`}
                value={item.name}
                required
                onChange={(event) => updateBranch(item.id, { name: event.target.value })}
              />
            </div>
            <div className="grid gap-3 sm:grid-cols-[1fr_8rem]">
              <div className="space-y-2">
                <Label htmlFor={`branch-city-${item.id}`}>{t("city")}</Label>
                <Input
                  id={`branch-city-${item.id}`}
                  value={item.city}
                  required
                  onChange={(event) => updateBranch(item.id, { city: event.target.value })}
                />
              </div>
              <div className="space-y-2">
                <Label htmlFor={`branch-code-${item.id}`}>{t("branchCode")}</Label>
                <Input
                  id={`branch-code-${item.id}`}
                  value={item.code}
                  required
                  maxLength={8}
                  onChange={(event) => updateBranch(item.id, { code: event.target.value.toUpperCase() })}
                />
              </div>
            </div>
            <div className="flex items-center gap-3">
              <Checkbox
                id={`branch-enabled-${item.id}`}
                checked={item.enabled}
                disabled={!item.provisioned}
                onCheckedChange={(checked) => updateBranch(item.id, { enabled: checked === true })}
              />
              <Label htmlFor={`branch-enabled-${item.id}`} className="font-normal">
                {t("branchEnabled")}
              </Label>
            </div>
            {!item.provisioned && (
              <p className="text-xs text-muted-foreground">{t("branchAwaitingAgent")}</p>
            )}
          </div>
        ))}
      </div>
      <div className="flex flex-wrap gap-3">
        <Button type="button" variant="outline" onClick={addBranch} disabled={mutation.isPending}>
          {t("addBranch")}
        </Button>
        <Button type="submit" disabled={mutation.isPending || draft.length === 0}>
          {mutation.isPending ? t("saving") : t("saveChanges")}
        </Button>
      </div>
    </form>
    <Dialog open={deleteCandidate !== null} onOpenChange={(open) => {
      if (!open) setDeleteCandidate(null);
    }}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("deleteBranchConfirmTitle")}</DialogTitle>
          <DialogDescription>
            {t("deleteBranchConfirmDescription").replace("{name}", deleteCandidate?.name ?? "")}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={() => setDeleteCandidate(null)}>
            {t("cancel")}
          </Button>
          <Button type="button" variant="destructive" onClick={() => void confirmDelete()} disabled={deleteMutation.isPending}>
            {deleteMutation.isPending ? t("deleting") : t("deleteBranch")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    </>
  );
}
