import type { Column } from "@tanstack/react-table";
import { ArrowDown, ArrowUp, ArrowUpDown, EyeOff } from "lucide-react";
import { Button } from "@/shared/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { useLanguage } from "@/i18n/language";

export function DataTableColumnHeader<TData, TValue>({
  column,
  title,
}: {
  column: Column<TData, TValue>;
  title: string;
}) {
  const { t } = useLanguage();
  if (!column.getCanSort()) return <div>{title}</div>;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" className="-ml-3 h-8 data-[state=open]:bg-accent">
          <span>{title}</span>
          {column.getIsSorted() === "desc" ? <ArrowDown className="ml-2 size-4" /> : column.getIsSorted() === "asc" ? <ArrowUp className="ml-2 size-4" /> : <ArrowUpDown className="ml-2 size-4" />}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        <DropdownMenuItem onSelect={() => column.toggleSorting(false)}><ArrowUp className="mr-2 size-3.5 text-muted-foreground/70" />{t("ascending")}</DropdownMenuItem>
        <DropdownMenuItem onSelect={() => column.toggleSorting(true)}><ArrowDown className="mr-2 size-3.5 text-muted-foreground/70" />{t("descending")}</DropdownMenuItem>
        {column.getCanHide() && <><DropdownMenuSeparator /><DropdownMenuItem onSelect={() => column.toggleVisibility(false)}><EyeOff className="mr-2 size-3.5 text-muted-foreground/70" />{t("hideColumn")}</DropdownMenuItem></>}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
