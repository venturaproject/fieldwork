import { useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { ArrowRight, BriefcaseBusiness, Search as SearchIcon } from "lucide-react";
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/shared/ui/command";
import { DialogDescription, DialogTitle } from "@/shared/ui/dialog";
import { DynamicSidebarData } from "@/app/shell/navigation-data";
import { useSearch } from "@/app/providers/search-context";
import { branchById } from "@/app/model/branches";
import { useLanguage } from "@/i18n/language";
import { useWorkOrders } from "@/features/work-orders/hooks/use-work-orders";

export function CommandMenu({ roles, permissions }: { roles: string[]; permissions: string[] }) {
  const { open, setOpen } = useSearch();
  const { t } = useLanguage();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const branch = branchById(params.get("branch"));
  const [query, setQuery] = useState("");
  const data = DynamicSidebarData();
  const pages = useMemo(
    () => data.navGroups.flatMap((group) => group.items.flatMap((item) =>
      item.url &&
      (!item.role || roles.includes(item.role)) &&
      (!item.permission || (
        Array.isArray(item.permission)
          ? item.permission.some((permission) => permissions.includes(permission))
          : permissions.includes(item.permission)
      ))
        ? [{ title: item.title, url: item.url }]
        : [],
    )),
    [data, permissions, roles],
  );
  const orders = useWorkOrders(branch, {
    enabled: open && query.trim().length > 0,
    staleTime: 10_000,
  });
  const matches = (orders.data ?? []).filter((order) =>
    `${order.description} ${order.id}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()),
  ).slice(0, 8);

  function run(action: () => void) {
    setOpen(false);
    setQuery("");
    action();
  }

  return (
    <CommandDialog
      modal
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setQuery("");
      }}
    >
      <DialogTitle className="sr-only">{t("commandTitle")}</DialogTitle>
      <DialogDescription className="sr-only">{t("commandDescription")}</DialogDescription>
      <CommandInput
        placeholder={t("globalSearchPlaceholder")}
        value={query}
        onValueChange={setQuery}
      />
      <CommandList>
        <CommandEmpty>{t("commandNoResults")}</CommandEmpty>
        <CommandGroup heading={t("commandPages")}>
          {pages.map((item) => (
            <CommandItem
              key={item.url}
              value={`${item.title} ${item.url}`}
              onSelect={() => run(() => navigate(item.url))}
            >
              <ArrowRight className="mr-2 size-4 text-muted-foreground" />
              {item.title}
            </CommandItem>
          ))}
        </CommandGroup>
        {!!query.trim() && (
          <>
            <CommandSeparator />
            <CommandGroup heading={t("commandOrders")}>
              {orders.isFetching && (
                <CommandItem disabled value="loading-orders">
                  <SearchIcon className="mr-2 size-4 animate-spin" />{t("loading")}
                </CommandItem>
              )}
              {matches.map((order) => (
                <CommandItem
                  key={order.id}
                  value={`${order.description} ${order.id}`}
                  onSelect={() => run(() => navigate(`/admin/work-orders?branch=${branch.id}`))}
                >
                  <BriefcaseBusiness className="mr-2 size-4 text-muted-foreground" />
                  <span className="truncate">{order.description}</span>
                </CommandItem>
              ))}
              {!orders.isFetching && matches.length === 0 && <CommandEmpty>{t("commandNoOrders")}</CommandEmpty>}
            </CommandGroup>
          </>
        )}
      </CommandList>
    </CommandDialog>
  );
}
