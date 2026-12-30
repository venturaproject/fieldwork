import { ChevronsLeft, ChevronsRight, ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { CardFooter } from "@/shared/ui/card";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";
import { useLanguage } from "@/i18n/language";

const pageSizes = [10, 20, 50, 100];

export function DataTablePagination({
  currentPage,
  lastPage,
  perPage,
  total,
  selectedCount,
  onPageChange,
  onPerPageChange,
}: {
  currentPage: number;
  lastPage: number;
  perPage: number;
  total: number;
  selectedCount: number;
  onPageChange: (page: number) => void;
  onPerPageChange: (value: string) => void;
}) {
  const { t } = useLanguage();
  const start = total === 0 ? 0 : (currentPage - 1) * perPage + 1;
  const end = Math.min(currentPage * perPage, total);
  return (
    <CardFooter className="flex flex-col items-start justify-between gap-4 py-4 sm:flex-row sm:items-center">
      <span className="text-sm text-muted-foreground">
        {selectedCount > 0 ? `${selectedCount} ${t("selectedOf")} ${total}` : `${t("showing")} ${start}–${end} ${t("of")} ${total}`}
      </span>
      <div className="flex flex-wrap items-center gap-4">
        <div className="flex items-center gap-2">
          <span className="whitespace-nowrap text-sm text-muted-foreground">{t("rowsPerPage")}</span>
          <Select value={String(perPage)} onValueChange={onPerPageChange}>
            <SelectTrigger className="h-8 w-[70px]"><SelectValue /></SelectTrigger>
            <SelectContent>
              {pageSizes.map((size) => <SelectItem key={size} value={String(size)}>{size}</SelectItem>)}
            </SelectContent>
          </Select>
        </div>
        <span className="whitespace-nowrap text-sm text-muted-foreground">{t("page")} {currentPage} {t("of")} {lastPage}</span>
        <div className="flex items-center gap-1">
          <Button variant="outline" size="icon" className="size-8" onClick={() => onPageChange(1)} disabled={currentPage === 1} aria-label={t("firstPage")}><ChevronsLeft className="size-4" /></Button>
          <Button variant="outline" size="icon" className="size-8" onClick={() => onPageChange(currentPage - 1)} disabled={currentPage === 1} aria-label={t("previousPage")}><ChevronLeft className="size-4" /></Button>
          <Button variant="outline" size="icon" className="size-8" onClick={() => onPageChange(currentPage + 1)} disabled={currentPage === lastPage} aria-label={t("nextPage")}><ChevronRight className="size-4" /></Button>
          <Button variant="outline" size="icon" className="size-8" onClick={() => onPageChange(lastPage)} disabled={currentPage === lastPage} aria-label={t("lastPage")}><ChevronsRight className="size-4" /></Button>
        </div>
      </div>
    </CardFooter>
  );
}
