import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  getCoreRowModel,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type SortingState,
} from "@tanstack/react-table";
import { toast } from "sonner";
import { MoreHorizontal, Plus, ShieldCheck, Trash2, Users } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { Checkbox } from "@/shared/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/shared/ui/dialog";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { Badge } from "@/shared/ui/badge";
import { DataTable } from "@/shared/components/data-table/data-table";
import { DataTableColumnHeader } from "@/shared/components/data-table/data-table-column-header";
import { DataTablePagination } from "@/shared/components/data-table/data-table-pagination";
import { DataTableViewOptions } from "@/shared/components/data-table/data-table-view-options";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/shared/ui/dropdown-menu";
import { globalIdentityApi, type GlobalIdentity, type GlobalIdentityMembership } from "@/features/access-control/api";
import { roleLabel, useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";

type Editor = { item: GlobalIdentity | null };

export default function GlobalIdentitiesPage({ branch }: { branch: Branch }) {
  const { t, language } = useLanguage();
  const queryClient = useQueryClient();
  const [editor, setEditor] = useState<Editor | null>(null);
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [memberships, setMemberships] = useState<GlobalIdentityMembership[]>([]);
  const [formError, setFormError] = useState("");
  const [filter, setFilter] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const identities = useQuery({
    queryKey: ["global-identities", branch.id],
    queryFn: () => globalIdentityApi.list(branch),
  });
  const audit = useQuery({
    queryKey: ["identity-audit", branch.id],
    queryFn: () => globalIdentityApi.audit(branch),
    refetchInterval: 30_000,
  });
  const branchStatuses = useQuery({
    queryKey: ["branch-runtime-status"],
    queryFn: globalIdentityApi.branches,
    retry: false,
    refetchInterval: 15_000,
  });
  const save = useMutation({
    mutationFn: () => editor?.item
      ? globalIdentityApi.update(branch, {
        id: editor.item.id,
        email,
        name,
        password: password || undefined,
        memberships,
      })
      : globalIdentityApi.create(branch, { email, name, password, memberships }),
    onSuccess: async () => {
      toast.success(t(editor?.item ? "globalIdentityUpdated" : "globalIdentityCreated"));
      setEditor(null);
      setFormError("");
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["global-identities", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["identity-audit", branch.id] }),
      ]);
    },
    onError: () => {
      const message = t("globalIdentitySaveFailed");
      setFormError(message);
      toast.error(t("globalIdentitySaveFailed"));
    },
  });

  function openEditor(item: GlobalIdentity | null) {
    setName(item?.name ?? "");
    setEmail(item?.email ?? "");
    setPassword("");
    const branchRoles = branchStatuses.data?.find((status) => status.id === branch.id)?.roles ?? [];
    setMemberships(item?.memberships.map((membership) => ({
      branch_id: membership.branch_id,
      roles: [...membership.roles],
    })) ?? [{
      branch_id: branch.id,
      roles: branchRoles.includes("branch_operator") ? ["branch_operator"] : branchRoles.slice(0, 1),
    }]);
    setFormError("");
    setEditor({ item });
  }

  function toggleRole(branchId: string, role: string, checked: boolean) {
    setMemberships((current) => current.map((membership) => membership.branch_id !== branchId
      ? membership
      : {
        ...membership,
        roles: checked
          ? [...new Set([...membership.roles, role])]
          : membership.roles.filter((item) => item !== role),
      }));
  }

  async function remove(item: GlobalIdentity) {
    if (!window.confirm(`${t("deleteGlobalIdentityConfirm")} ${item.email}?`)) return;
    try {
      await globalIdentityApi.delete(branch, item.id);
      toast.success(t("globalIdentityDeleted"));
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["global-identities", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["identity-audit", branch.id] }),
      ]);
    } catch {
      toast.error(t("globalIdentityDeleteFailed"));
    }
  }

  const currentBranchStatus = branchStatuses.data?.find((item) => item.id === branch.id);
  const availableBranches = currentBranchStatus?.enabled && currentBranchStatus.provisioned
    ? [currentBranchStatus]
    : [];
  const formatDate = (value: string) => new Intl.DateTimeFormat(language, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
  const columns = useMemo<ColumnDef<GlobalIdentity>[]>(() => [
    {
      accessorKey: "name",
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("name")} />,
      cell: ({ row }) => <div className="min-w-48"><p className="font-medium">{row.original.name}</p><p className="text-xs text-muted-foreground">{row.original.email}</p></div>,
    },
    {
      id: "memberships",
      accessorFn: (row) => row.memberships.map((item) => `${item.branch_id} ${item.roles.join(" ")}`).join(" "),
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("branchMemberships")} />,
      cell: ({ row }) => <div className="flex min-w-56 flex-wrap gap-1">{row.original.memberships.map((membership) => {
        const status = branchStatuses.data?.find((candidate) => candidate.id === membership.branch_id);
        return <Badge variant="outline" key={membership.branch_id}>{status?.code ?? membership.branch_id}: {membership.roles.map((role) => roleLabel(role, t)).join(", ") || t("noRoles")}</Badge>;
      })}</div>,
    },
    {
      accessorKey: "created_at",
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("createdAt")} />,
      cell: ({ row }) => <time className="whitespace-nowrap text-xs text-muted-foreground">{formatDate(row.original.created_at)}</time>,
    },
    {
      id: "actions",
      enableHiding: false,
      enableSorting: false,
      header: () => <span className="sr-only">{t("actions")}</span>,
      cell: ({ row }) => <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon" aria-label={`${t("actions")}: ${row.original.email}`}><MoreHorizontal className="size-4" /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => openEditor(row.original)}>{t("edit")}</DropdownMenuItem>
          <DropdownMenuItem className="text-destructive" onSelect={() => void remove(row.original)}>
            <Trash2 className="mr-2 size-4" />{t("delete")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>,
    },
  ], [branchStatuses.data, language, t]);
  const table = useReactTable({
    data: identities.data ?? [],
    columns,
    state: { globalFilter: filter, sorting },
    onGlobalFilterChange: setFilter,
    onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
    initialState: { pagination: { pageSize: 10 } },
  });
  const pagination = table.getState().pagination;

  return (
    <main className="space-y-5">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">{t("globalIdentities")}</h1>
          <p className="mt-1 max-w-2xl text-sm text-muted-foreground">{t("branchIdentityScopeHint")} {branch.name}.</p>
        </div>
        <Button onClick={() => openEditor(null)} disabled={!availableBranches.length}>
          <Plus className="size-4" />{t("addGlobalIdentity")}
        </Button>
      </header>

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2"><Users className="size-4" />{t("identitiesAndMemberships")}</CardTitle>
          <CardDescription>{t("identityMembershipsHint")}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          {identities.isPending ? (
            <div className="h-20 animate-pulse rounded bg-muted/40" />
          ) : identities.isError ? (
            <p role="alert" className="text-sm text-destructive">{t("globalIdentitiesLoadFailed")}</p>
          ) : (
            <>
              <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                <Input value={filter} onChange={(event) => setFilter(event.target.value)} placeholder={t("filterGlobalIdentities")} className="h-9 sm:max-w-xs" />
                <DataTableViewOptions table={table} columnLabels={{ name: t("name"), memberships: t("branchMemberships"), created_at: t("createdAt") }} />
              </div>
              <div className="overflow-x-auto rounded-md border">
                <DataTable table={table} colCount={columns.length} emptyMessage={t("noGlobalIdentities")} />
              </div>
              {identities.data?.length ? (
                <DataTablePagination
                  currentPage={pagination.pageIndex + 1}
                  lastPage={Math.max(1, table.getPageCount())}
                  perPage={pagination.pageSize}
                  total={table.getFilteredRowModel().rows.length}
                  selectedCount={0}
                  onPageChange={(value) => table.setPageIndex(value - 1)}
                  onPerPageChange={(value) => table.setPageSize(Number(value))}
                />
              ) : null}
            </>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2"><ShieldCheck className="size-4" />{t("identityAudit")}</CardTitle>
          <CardDescription>{t("identityAuditHint")}</CardDescription>
        </CardHeader>
        <CardContent className="divide-y">
          {audit.isPending ? <div className="h-16 animate-pulse rounded bg-muted/40" /> : audit.isError ? (
            <p role="alert" className="text-sm text-destructive">{t("identityAuditLoadFailed")}</p>
          ) : audit.data?.length ? audit.data.map((event) => (
            <div key={event.id} className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <div>
                <p className="text-sm font-medium">{t(event.event_type)}</p>
                <p className="text-xs text-muted-foreground">
                  {event.actor_email ?? t("systemActor")} · {event.actor_branch_id ?? t("centralService")}
                  {event.target_email ? ` · ${event.target_email}` : ""}
                </p>
              </div>
              <time className="text-xs text-muted-foreground">{formatDate(event.created_at)}</time>
            </div>
          )) : <p className="py-5 text-center text-sm text-muted-foreground">{t("noAuditEvents")}</p>}
        </CardContent>
      </Card>

      <Dialog open={Boolean(editor)} onOpenChange={(open) => !open && setEditor(null)}>
        <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t(editor?.item ? "editGlobalIdentity" : "addGlobalIdentity")}</DialogTitle>
            <DialogDescription>{t("globalIdentityEditorHint")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-4 py-2">
            <div className="grid gap-2">
              <Label htmlFor="global-name">{t("name")}</Label>
              <Input id="global-name" value={name} disabled={Boolean(editor?.item?.has_other_memberships)} onChange={(event) => setName(event.target.value)} />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="global-email">{t("email")}</Label>
              <Input id="global-email" type="email" value={email} disabled={Boolean(editor?.item?.has_other_memberships)} onChange={(event) => setEmail(event.target.value)} />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="global-password">{t(editor?.item ? "newPasswordOptional" : "password")}</Label>
              <Input id="global-password" type="password" autoComplete="new-password" maxLength={256} value={password} disabled={Boolean(editor?.item?.has_other_memberships)} onChange={(event) => setPassword(event.target.value)} />
            </div>
            {editor?.item?.has_other_memberships && <p className="text-xs text-muted-foreground">{t("sharedIdentityProfileHint")}</p>}
            <div className="grid gap-2">
              <Label>{t("branchMemberships")}</Label>
              <p className="text-xs text-muted-foreground">{t("membershipRoleHint")}</p>
              {availableBranches.map((item) => {
                const membership = memberships.find((value) => value.branch_id === item.id);
                return (
                  <div key={item.id} className="rounded-md border p-3">
                    <div className="flex items-center gap-2">
                      <Checkbox id={`membership-${item.id}`} checked={Boolean(membership)} disabled />
                      <Label htmlFor={`membership-${item.id}`} className="font-medium">{item.name}</Label>
                      <Badge variant={item.online ? "secondary" : "outline"} className="ml-auto">{item.online ? t("branchOnline") : t("branchOffline")}</Badge>
                    </div>
                    {membership && (
                      <div className="mt-3 flex flex-wrap gap-x-4 gap-y-2 pl-6">
                        {item.roles.map((role) => (
                          <label className="flex items-center gap-2 text-sm" key={role}>
                            <Checkbox checked={membership.roles.includes(role)} onCheckedChange={(checked) => toggleRole(item.id, role, checked === true)} />
                            {roleLabel(role, t)}
                          </label>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
              {!availableBranches.length && <p className="text-sm text-amber-700">{t("noBranchesForMembership")}</p>}
            </div>
            {formError && <p role="alert" className="text-sm text-destructive">{formError}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setEditor(null)}>{t("cancel")}</Button>
            <Button
              onClick={() => {
                if (!name.trim() || !email.includes("@") || memberships.length === 0 || (!editor?.item && password.length < 10) || (password && password.length < 10)) {
                  setFormError(t("globalIdentityValidation"));
                  return;
                }
                setFormError("");
                save.mutate();
              }}
              disabled={save.isPending}
            >
              {save.isPending ? t("saving") : t("save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </main>
  );
}
