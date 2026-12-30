import { useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  getCoreRowModel,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type SortingState,
} from "@tanstack/react-table";
import { MoreHorizontal, Plus, Shield, ShieldAlert, Trash2, UserRound } from "lucide-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { DataTable } from "@/shared/components/data-table/data-table";
import { DataTableColumnHeader } from "@/shared/components/data-table/data-table-column-header";
import { DataTablePagination } from "@/shared/components/data-table/data-table-pagination";
import { DataTableViewOptions } from "@/shared/components/data-table/data-table-view-options";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/shared/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { accessControlApi, permissionDescription, permissionLabel, type AdminPermission, type AdminRole, type AdminUser } from "@/features/access-control/api";
import { roleLabel, useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";

type Mode = "users" | "roles" | "permissions";
type RecordRow = AdminUser | AdminRole | AdminPermission;

export default function AccessControlPage({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { pathname } = useLocation();
  const mode: Mode = pathname.endsWith("/roles") ? "roles" : pathname.endsWith("/permissions") ? "permissions" : "users";
  const [filter, setFilter] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const [editor, setEditor] = useState<RecordRow | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [error, setError] = useState("");
  const users = useQuery({ queryKey: ["admin-users", branch.id], queryFn: () => accessControlApi.users(branch), enabled: mode === "users" });
  const roles = useQuery({ queryKey: ["admin-roles", branch.id], queryFn: () => accessControlApi.roles(branch) });
  const permissions = useQuery({ queryKey: ["admin-permissions", branch.id], queryFn: () => accessControlApi.permissions(branch) });
  const data: RecordRow[] = mode === "users" ? users.data ?? [] : mode === "roles" ? roles.data ?? [] : permissions.data ?? [];
  const selectedMode = mode;
  const columns = useMemo<ColumnDef<RecordRow>[]>(() => [
    {
      id: "name",
      accessorFn: (row) => "name" in row ? row.name : "",
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("name")} />,
      cell: ({ row }) => {
        const item = row.original;
        if (selectedMode === "users") {
          const user = item as AdminUser;
          const initials = user.name.split(/\s+/).slice(0, 2).map((part) => part[0] ?? "").join("").toUpperCase();
          return <div className="flex items-center gap-3"><span className="grid size-9 shrink-0 place-items-center overflow-hidden rounded-full bg-primary/10 text-xs font-semibold text-primary">{user.avatar ? <img src={user.avatar} alt="" className="size-full object-cover" /> : initials || <UserRound className="size-4" />}</span><div className="min-w-0"><p className="truncate font-medium">{user.name}</p><p className="truncate text-xs text-muted-foreground">{user.email}</p></div></div>;
        }
        if (selectedMode === "permissions") {
          const value = item as AdminPermission;
          return <div><p className="font-medium">{permissionLabel(value.name, t)}</p><code className="text-xs text-muted-foreground">{value.name}</code></div>;
        }
        return <span className="font-medium">{roleLabel((item as AdminRole).name, t)}</span>;
      },
    },
    {
      id: "details",
      accessorFn: (row) => selectedMode === "users" ? (row as AdminUser).roles.join(", ") : selectedMode === "roles" ? (row as AdminRole).permissions.join(", ") : (row as AdminPermission).description,
      header: ({ column }) => <DataTableColumnHeader column={column} title={selectedMode === "users" ? t("roles") : selectedMode === "roles" ? t("permissions") : t("description")} />,
      cell: ({ row }) => {
        const item = row.original;
        if (selectedMode === "permissions") return <span className="text-sm text-muted-foreground">{permissionDescription((item as AdminPermission).name, (item as AdminPermission).description, t) || "—"}</span>;
        const values = selectedMode === "users" ? (item as AdminUser).roles : (item as AdminRole).permissions;
        return <div className="flex max-w-lg flex-wrap gap-1">{values.length ? values.map((value) => <Badge variant="outline" key={value}>{selectedMode === "roles" ? permissionLabel(value, t) : roleLabel(value, t)}</Badge>) : <span className="text-sm text-muted-foreground">—</span>}</div>;
      },
    },
    ...(selectedMode === "roles" ? [{
      id: "users_count",
      accessorFn: (row: RecordRow) => (row as AdminRole).users_count,
      header: ({ column }: { column: import("@tanstack/react-table").Column<RecordRow> }) => <DataTableColumnHeader column={column} title={t("assignedUsers")} />,
      cell: ({ row }: { row: { original: RecordRow } }) => <span>{(row.original as AdminRole).users_count}</span>,
    }] : selectedMode === "permissions" ? [{
      id: "roles_count",
      accessorFn: (row: RecordRow) => (row as AdminPermission).roles_count,
      header: ({ column }: { column: import("@tanstack/react-table").Column<RecordRow> }) => <DataTableColumnHeader column={column} title={t("assignedRoles")} />,
      cell: ({ row }: { row: { original: RecordRow } }) => <span>{(row.original as AdminPermission).roles_count}</span>,
    }] : []),
    {
      id: "actions",
      enableHiding: false,
      enableSorting: false,
      header: () => <span className="sr-only">{t("actions")}</span>,
      cell: ({ row }) => {
        const item = row.original;
        const protectedRole = selectedMode === "roles" && (item as AdminRole).is_system;
        return <DropdownMenu><DropdownMenuTrigger asChild><Button variant="ghost" size="icon" aria-label={t("actions")}><MoreHorizontal className="size-4" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end">
          {!protectedRole && <DropdownMenuItem onSelect={() => { setError(""); setEditor(item); setDialogOpen(true); }}>{t("edit")}</DropdownMenuItem>}
          {!protectedRole && <DropdownMenuItem className="text-destructive" onSelect={() => void removeRecord(item)}><Trash2 className="mr-2 size-4" />{t("delete")}</DropdownMenuItem>}
          {protectedRole && <DropdownMenuItem disabled>{t("systemRoleLocked")}</DropdownMenuItem>}
        </DropdownMenuContent></DropdownMenu>;
      },
    },
  ], [selectedMode, t]);

  const save = useMutation({
    mutationFn: async (value: { name: string; email?: string; password?: string; roles?: string[]; permissions?: string[]; description?: string }) => {
      if (mode === "users") {
        const body = { name: value.name, email: value.email ?? "", password: value.password ?? "", roles: value.roles ?? [] };
        return editor ? accessControlApi.updateUser(branch, (editor as AdminUser).id, body) : accessControlApi.createUser(branch, body);
      }
      if (mode === "roles") {
        const role = editor as AdminRole | null;
        return accessControlApi.saveRole(branch, { name: value.name, permissions: value.permissions ?? [] }, role?.id);
      }
      const permission = editor as AdminPermission | null;
      return accessControlApi.savePermission(branch, { name: value.name, description: value.description ?? "" }, permission?.id);
    },
    onSuccess: async () => {
      const actionKey = mode === "users"
        ? editor ? "userUpdated" : "userCreated"
        : mode === "roles"
          ? editor ? "roleUpdated" : "roleCreated"
          : editor ? "permissionUpdated" : "permissionCreated";
      toast.success(t(actionKey));
      setDialogOpen(false);
      setEditor(null);
      setError("");
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["admin-users", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["admin-roles", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["admin-permissions", branch.id] }),
      ]);
    },
    onError: () => {
      setError(t("saveFailed"));
      toast.error(t("crudSaveFailed"));
    },
  });

  async function removeRecord(item: RecordRow) {
    const name = "name" in item ? item.name : "";
    if (!window.confirm(`${t("confirmDelete")} ${name}?`)) return;
    try {
      if (mode === "users") await accessControlApi.deleteUser(branch, (item as AdminUser).id);
      else if (mode === "roles") await accessControlApi.deleteRole(branch, (item as AdminRole).id);
      else await accessControlApi.deletePermission(branch, (item as AdminPermission).id);
      toast.success(t(mode === "users" ? "userDeleted" : mode === "roles" ? "roleDeleted" : "permissionDeleted"));
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["admin-users", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["admin-roles", branch.id] }),
        queryClient.invalidateQueries({ queryKey: ["admin-permissions", branch.id] }),
      ]);
    } catch {
      setError(t("deleteFailed"));
      toast.error(t("crudDeleteFailed"));
    }
  }

  const table = useReactTable({
    data,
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
  const page = table.getState().pagination;
  const isPending = mode === "users" ? users.isPending : mode === "roles" ? roles.isPending : permissions.isPending;
  const queryError = mode === "users" ? users.error : mode === "roles" ? roles.error : permissions.error;
  const title = mode === "users" ? t("users") : mode === "roles" ? t("roles") : t("permissions");

  return (
    <main className="space-y-5">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div><h1 className="text-2xl font-bold tracking-tight">{t("accessControl")}</h1><p className="mt-1 text-sm text-muted-foreground">{t("accessControlDescription")}</p></div>
      </header>
      <nav className="border-b" aria-label={t("accessControl")}><div className="-mb-px flex gap-1">{(["users", "roles", "permissions"] as const).map((tab) => <Button key={tab} variant="ghost" onClick={() => navigate(`/admin/${tab}?branch=${branch.id}`)} className={`rounded-none border-b-2 px-4 ${mode === tab ? "border-primary text-foreground" : "border-transparent text-muted-foreground"}`} aria-current={mode === tab ? "page" : undefined}>{t(tab)}</Button>)}</div></nav>
      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div><CardTitle className="flex items-center gap-2">{mode === "roles" ? <Shield className="size-5" /> : mode === "permissions" ? <ShieldAlert className="size-5" /> : <UserRound className="size-5" />}{title}</CardTitle><CardDescription>{mode === "users" ? t("manageUsers") : mode === "roles" ? t("manageRoles") : t("managePermissions")}</CardDescription></div>
            <Button onClick={() => { setError(""); setEditor(null); setDialogOpen(true); }}><Plus className="size-4" />{mode === "users" ? t("addUser") : mode === "roles" ? t("addRole") : t("addPermission")}</Button>
          </div>
          <div className="flex flex-col gap-2 pt-2 sm:flex-row sm:items-center sm:justify-between">
            <Input value={filter} onChange={(event) => setFilter(event.target.value)} placeholder={t("filterAccess")} className="h-9 sm:max-w-xs" />
            <DataTableViewOptions table={table} columnLabels={{ name: t("name"), details: mode === "users" ? t("roles") : mode === "roles" ? t("permissions") : t("description"), users_count: t("assignedUsers"), roles_count: t("assignedRoles") }} />
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
          {queryError && <p role="alert" className="text-sm text-destructive">{queryError.message}</p>}
          <div className="overflow-x-auto rounded-md border">
            {isPending ? <div className="space-y-3 p-5"><div className="h-8 animate-pulse rounded bg-muted" /><div className="h-8 animate-pulse rounded bg-muted" /></div> : <DataTable table={table} colCount={columns.length} emptyMessage={t("noAccessEntries")} />}
          </div>
          {!isPending && <DataTablePagination currentPage={page.pageIndex + 1} lastPage={Math.max(1, table.getPageCount())} perPage={page.pageSize} total={table.getFilteredRowModel().rows.length} selectedCount={0} onPageChange={(value) => table.setPageIndex(value - 1)} onPerPageChange={(value) => table.setPageSize(Number(value))} />}
        </CardContent>
      </Card>
      <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
        <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-lg">
          <DialogHeader><DialogTitle>{editor ? t("edit") : mode === "users" ? t("addUser") : mode === "roles" ? t("addRole") : t("addPermission")}</DialogTitle><DialogDescription>{mode === "users" ? t("userFormHint") : mode === "roles" ? t("roleFormHint") : t("permissionFormHint")}</DialogDescription></DialogHeader>
          <AccessEditor key={`${mode}-${editor && "id" in editor ? editor.id : "new"}`} mode={mode} initial={editor} roles={roles.data ?? []} permissions={permissions.data ?? []} saving={save.isPending} error={error} onCancel={() => setDialogOpen(false)} onSave={(value) => save.mutate(value)} />
        </DialogContent>
      </Dialog>
    </main>
  );
}

function AccessEditor({
  mode,
  initial,
  roles,
  permissions,
  saving,
  error,
  onCancel,
  onSave,
}: {
  mode: Mode;
  initial: RecordRow | null;
  roles: AdminRole[];
  permissions: AdminPermission[];
  saving: boolean;
  error: string;
  onCancel: () => void;
  onSave: (value: { name: string; email?: string; password?: string; roles?: string[]; permissions?: string[]; description?: string }) => void;
}) {
  const { t } = useLanguage();
  const user = initial && "email" in initial ? initial as AdminUser : null;
  const role = initial && "permissions" in initial ? initial as AdminRole : null;
  const permission = initial && "description" in initial ? initial as AdminPermission : null;
  const [name, setName] = useState(user?.name ?? role?.name ?? permission?.name ?? "");
  const [email, setEmail] = useState(user?.email ?? "");
  const [password, setPassword] = useState("");
  const [description, setDescription] = useState(permission?.description ?? "");
  const [selectedRoles, setSelectedRoles] = useState<string[]>(user?.roles ?? []);
  const [selectedPermissions, setSelectedPermissions] = useState<string[]>(role?.permissions ?? []);

  function toggle(value: string, current: string[], set: (next: string[]) => void) {
    set(current.includes(value) ? current.filter((entry) => entry !== value) : [...current, value]);
  }
  function submit(event: React.FormEvent) {
    event.preventDefault();
    if (mode === "users") onSave({ name, email, password, roles: selectedRoles });
    else if (mode === "roles") onSave({ name, permissions: selectedPermissions });
    else onSave({ name, description });
  }

  return <form onSubmit={submit} className="space-y-4">
    {mode === "users" ? <>
      <div className="space-y-2"><Label htmlFor="access-name">{t("fullName")}</Label><Input id="access-name" value={name} onChange={(event) => setName(event.target.value)} required maxLength={120} /></div>
      <div className="space-y-2"><Label htmlFor="access-email">{t("email")}</Label><Input id="access-email" type="email" value={email} onChange={(event) => setEmail(event.target.value)} required /></div>
      <div className="space-y-2"><Label htmlFor="access-password">{t("password")} {user && `(${t("optional")})`}</Label><Input id="access-password" type="password" value={password} onChange={(event) => setPassword(event.target.value)} required={!user} minLength={10} autoComplete="new-password" /></div>
      <fieldset className="space-y-2"><legend className="text-sm font-medium">{t("roles")}</legend><div className="max-h-40 space-y-2 overflow-y-auto rounded-md border p-3">{roles.map((item) => <label key={item.id} className="flex items-center gap-2 text-sm"><input type="checkbox" checked={selectedRoles.includes(item.name)} onChange={() => toggle(item.name, selectedRoles, setSelectedRoles)} />{roleLabel(item.name, t)}</label>)}</div></fieldset>
    </> : mode === "roles" ? <>
      <div className="space-y-2"><Label htmlFor="access-name">{t("name")}</Label><Input id="access-name" value={name} onChange={(event) => setName(event.target.value)} required maxLength={80} disabled={role?.is_system} /></div>
      <fieldset className="space-y-2"><legend className="text-sm font-medium">{t("permissions")}</legend><div className="max-h-64 space-y-2 overflow-y-auto rounded-md border p-3">{permissions.map((item) => <label key={item.id} className="flex items-start gap-2 text-sm"><input type="checkbox" className="mt-1" checked={selectedPermissions.includes(item.name)} onChange={() => toggle(item.name, selectedPermissions, setSelectedPermissions)} /> <span><span className="font-medium">{permissionLabel(item.name, t)}</span><code className="ml-2 text-xs text-muted-foreground">{item.name}</code><span className="block text-xs text-muted-foreground">{permissionDescription(item.name, item.description, t)}</span></span></label>)}</div></fieldset>
    </> : <>
      <div className="space-y-2"><Label htmlFor="access-name">{t("permission")}</Label><Input id="access-name" value={name} onChange={(event) => setName(event.target.value)} required placeholder={t("permissionNamePlaceholder")} maxLength={100} /></div>
      <div className="space-y-2"><Label htmlFor="access-description">{t("description")}</Label><Input id="access-description" value={description} onChange={(event) => setDescription(event.target.value)} maxLength={200} /></div>
    </>}
    {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
    <DialogFooter><Button type="button" variant="outline" onClick={onCancel}>{t("cancel")}</Button><Button type="submit" disabled={saving}>{saving ? t("saving") : t("save")}</Button></DialogFooter>
  </form>;
}
