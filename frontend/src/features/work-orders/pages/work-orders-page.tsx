import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { z } from "zod";
import {
  getCoreRowModel,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type SortingState,
} from "@tanstack/react-table";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ClipboardList, MoreVertical, Plus, RefreshCw } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { DataTable } from "@/shared/components/data-table/data-table";
import { DataTableColumnHeader } from "@/shared/components/data-table/data-table-column-header";
import { DataTablePagination } from "@/shared/components/data-table/data-table-pagination";
import { DataTableViewOptions } from "@/shared/components/data-table/data-table-view-options";
import { createWorkOrder, recoveryHintKey, retryWorkOrder } from "@/features/work-orders/api";
import { useWorkOrders, workOrdersKey } from "@/features/work-orders/hooks/use-work-orders";
import { useLanguage } from "@/i18n/language";
import type { Branch } from "@/domain/branch";
import type { WorkOrder } from "@/domain/work-order";

type FormValues = { description: string };

export default function WorkOrdersPage({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const queryClient = useQueryClient();
  const [globalFilter, setGlobalFilter] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const schema = useMemo(() => z.object({
    description: z.string().trim().min(1, t("orderValidation")).max(500, t("orderTooLong")),
  }), [t]);
  const orders = useWorkOrders(branch, { refetchInterval: 3_000 });
  const form = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: { description: "" },
  });
  const create = useMutation({
    mutationFn: (values: FormValues) => createWorkOrder(branch, values.description),
    onSuccess: async () => {
      form.reset();
      toast.success(t("workOrderCreated"));
      await queryClient.invalidateQueries({ queryKey: workOrdersKey(branch.id) });
    },
    onError: () => toast.error(t("workOrderCreateFailed")),
  });
  const retry = useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => retryWorkOrder(branch, id, reason),
    onSuccess: async () => {
      toast.success(t("workOrderRetryQueued"));
      await queryClient.invalidateQueries({ queryKey: workOrdersKey(branch.id) });
    },
    onError: () => toast.error(t("workOrderRetryFailed")),
  });
  const columns = useMemo<ColumnDef<WorkOrder>[]>(() => [
    {
      accessorKey: "description",
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("workOrder")} />,
      cell: ({ row }) => (
        <div className="min-w-[18rem] max-w-[34rem]">
          <p className="line-clamp-2 font-medium">{row.original.description}</p>
          <p className="mt-1 text-xs text-muted-foreground">{t("branch")}: {branch.name} · <span className="font-mono">{row.original.id.slice(0, 8)}</span></p>
        </div>
      ),
    },
    {
      accessorKey: "sync_status",
      header: ({ column }) => <DataTableColumnHeader column={column} title={t("status")} />,
      cell: ({ row }) => {
        const status = row.original.sync_status;
        const confirmed = status === "confirmed";
        const rejected = status === "rejected";
        return (
          <div className="grid justify-items-start gap-1">
            <span className={`rounded-full px-2 py-1 text-xs font-medium ${confirmed ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-400" : rejected ? "bg-destructive/10 text-destructive" : "bg-amber-500/10 text-amber-700 dark:text-amber-400"}`}>
              {confirmed ? t("confirmedSingular") : rejected ? t("rejectedSingular") : t("pendingSingular")}
            </span>
            {row.original.sync_error && (
              <span className="grid max-w-64 gap-0.5">
                <span className="text-xs text-destructive" title={row.original.sync_error}>{row.original.sync_error}</span>
                <span className="text-xs text-muted-foreground">{t(recoveryHintKey(row.original.sync_error))}</span>
              </span>
            )}
          </div>
        );
      },
    },
    {
      id: "actions",
      enableHiding: false,
      enableSorting: false,
      header: () => <span className="sr-only">{t("actions")}</span>,
      cell: ({ row }) => (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="ghost" size="icon" className="size-8" aria-label={`${t("rowActions")}: ${row.original.description}`}><MoreVertical className="size-4" /></Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-52">
            {row.original.sync_status === "rejected" && (
              <DropdownMenuItem
                disabled={retry.isPending}
                onSelect={() => {
                  const reason = window.prompt(t("syncDecisionReasonPlaceholder"));
                  if (reason?.trim()) retry.mutate({ id: row.original.id, reason: reason.trim() });
                }}
              >
                <RefreshCw className="mr-2 size-4" />{t("retryRejected")}
              </DropdownMenuItem>
            )}
            <DropdownMenuItem asChild><Link to={`/admin/sync?branch=${branch.id}`}><RefreshCw className="mr-2 size-4" />{t("sync")}</Link></DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      ),
    },
  ], [branch.id, branch.name, retry, t]);
  const table = useReactTable({
    data: orders.data ?? [],
    columns,
    state: { globalFilter, sorting },
    onGlobalFilterChange: setGlobalFilter,
    onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
    initialState: { pagination: { pageSize: 10 } },
  });
  const pagination = table.getState().pagination;

  return (
    <main className="space-y-4">
      <div className="mb-2">
        <h1 className="text-2xl font-bold tracking-tight">{t("workOrders")}</h1>
        <p className="mt-1 text-sm text-muted-foreground">{t("branchOrdersHint")} {branch.name}.</p>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>{t("createOrder")}</CardTitle>
          <CardDescription>{t("createOrderHint")}</CardDescription>
        </CardHeader>
        <CardContent>
          <form
            className="flex flex-col items-start gap-4 sm:flex-row sm:items-end"
            onSubmit={form.handleSubmit((values) => create.mutate(values))}
          >
            <div className="grid w-full flex-1 gap-2">
              <Label htmlFor="description">{t("orderDescription")}</Label>
              <Input id="description" placeholder={t("orderPlaceholder")} maxLength={500} {...form.register("description")} />
              {form.formState.errors.description && (
                <p className="text-sm text-destructive">{form.formState.errors.description.message}</p>
              )}
            </div>
            <Button type="submit" disabled={create.isPending}>
              <Plus className="size-4" />{create.isPending ? t("saving") : t("saveLocal")}
            </Button>
            {create.isError && <p className="text-sm text-destructive">{t("workOrderSaveFailed")}</p>}
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="flex flex-row items-center justify-between space-y-0">
          <div>
          <CardTitle>{t("branchOrders")}</CardTitle>
          <CardDescription>{table.getFilteredRowModel().rows.length} {t("ordersCount")}</CardDescription>
          </div>
          <ClipboardList className="size-5 text-muted-foreground" />
        </CardHeader>
        <CardContent className="space-y-4">
          {orders.isError ? (
            <p className="text-sm text-destructive">{t("workOrdersLoadFailed")}</p>
          ) : orders.isPending ? (
            <div className="space-y-3">{[0, 1, 2].map((item) => <div key={item} className="h-10 animate-pulse rounded bg-muted/40" />)}</div>
          ) : orders.data?.length ? (
            <div className="space-y-4">
              <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                <Input value={globalFilter} onChange={(event) => setGlobalFilter(event.target.value)} placeholder={t("filterOrders")} className="h-9 sm:max-w-xs" />
                <DataTableViewOptions table={table} columnLabels={{ description: t("workOrder"), sync_status: t("status") }} />
              </div>
              <div className="overflow-x-auto rounded-md border">
                <DataTable table={table} colCount={columns.length} emptyMessage={t("noFilterResults")} />
              </div>
              <DataTablePagination
                currentPage={pagination.pageIndex + 1}
                lastPage={Math.max(1, table.getPageCount())}
                perPage={pagination.pageSize}
                total={table.getFilteredRowModel().rows.length}
                selectedCount={0}
                onPageChange={(page) => table.setPageIndex(page - 1)}
                onPerPageChange={(value) => table.setPageSize(Number(value))}
              />
            </div>
          ) : (
            <p className="py-8 text-center text-sm text-muted-foreground">{t("noOrders")}</p>
          )}
        </CardContent>
      </Card>
    </main>
  );
}

