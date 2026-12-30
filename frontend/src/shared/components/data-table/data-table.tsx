import { flexRender, type Table as TanstackTable } from "@tanstack/react-table";
import { GripVertical } from "lucide-react";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/shared/ui/table";
import { useLanguage } from "@/i18n/language";

type DataTableProps<T> = {
  table: TanstackTable<T>;
  colCount: number;
  emptyMessage?: string;
  onDragStart?: (id: string) => void;
  onDrop?: (id: string) => void;
  fixedColumnIds?: string[];
};

export function DataTable<T>({
  table,
  colCount,
  emptyMessage,
  onDragStart = () => {},
  onDrop = () => {},
  fixedColumnIds = ["select", "actions"],
}: DataTableProps<T>) {
  const { t } = useLanguage();
  return (
    <Table>
      <TableHeader>
        {table.getHeaderGroups().map((group) => (
          <TableRow key={group.id}>
            {group.headers.map((header) => {
              const fixed = fixedColumnIds.includes(header.column.id);
              return (
                <TableHead
                  key={header.id}
                  draggable={!fixed}
                  onDragStart={!fixed ? () => onDragStart(header.column.id) : undefined}
                  onDragOver={!fixed ? (event) => event.preventDefault() : undefined}
                  onDrop={!fixed ? () => onDrop(header.column.id) : undefined}
                  className={!fixed ? "cursor-grab select-none" : undefined}
                >
                  <div className="flex items-center gap-1">
                    {!fixed && <GripVertical className="size-3.5 shrink-0 text-muted-foreground/50" />}
                    {header.isPlaceholder ? null : flexRender(header.column.columnDef.header, header.getContext())}
                  </div>
                </TableHead>
              );
            })}
          </TableRow>
        ))}
      </TableHeader>
      <TableBody>
        {table.getRowModel().rows.length === 0 ? (
          <TableRow>
            <TableCell colSpan={colCount} className="h-24 text-center text-muted-foreground">{emptyMessage ?? t("tableNoResults")}</TableCell>
          </TableRow>
        ) : table.getRowModel().rows.map((row) => (
          <TableRow key={row.id}>
            {row.getVisibleCells().map((cell) => (
              <TableCell key={cell.id}>{flexRender(cell.column.columnDef.cell, cell.getContext())}</TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
