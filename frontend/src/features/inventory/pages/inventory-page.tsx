import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PackageOpen } from "lucide-react";
import { toast } from "sonner";
import type { Branch } from "@/domain/branch";
import { consumeInventory, listInventory } from "@/features/inventory/api";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { Input } from "@/shared/ui/input";
import { useLanguage } from "@/i18n/language";

export default function InventoryPage({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const queryClient = useQueryClient();
  const [quantities, setQuantities] = useState<Record<string, string>>({});
  const key = ["inventory", branch.id] as const;
  const inventory = useQuery({
    queryKey: key,
    queryFn: () => listInventory(branch),
    refetchInterval: 5_000,
  });
  const consume = useMutation({
    mutationFn: ({ itemId, quantity }: { itemId: string; quantity: number }) =>
      consumeInventory(branch, itemId, quantity),
    onSuccess: async () => {
      toast.success(t("inventorySaved"));
      await queryClient.invalidateQueries({ queryKey: key });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <main className="space-y-4">
      <header>
        <h1 className="text-2xl font-bold tracking-tight">{t("inventory")}</h1>
        <p className="mt-1 text-sm text-muted-foreground">{t("inventoryBranchHint")} {branch.name}.</p>
      </header>
      {inventory.isError && <p role="alert" className="text-sm text-destructive">{inventory.error.message}</p>}
      {inventory.isPending ? (
        <p className="text-sm text-muted-foreground">{t("loadingInventory")}</p>
      ) : inventory.data?.length ? (
        <section className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {inventory.data.map((item) => {
            const quantity = Number(quantities[item.id] ?? "1");
            const validQuantity = Number.isSafeInteger(quantity) && quantity > 0;
            return (
              <Card key={item.id}>
                <CardHeader>
                  <CardTitle>{item.name}</CardTitle>
                  <CardDescription>{t("inventoryAvailable")}: {item.available} {item.unit}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p className="text-sm text-muted-foreground">
                    {t("inventoryConsumed")}: {item.consumed + item.pending} / {item.quota} {item.unit}
                    {item.pending > 0 && ` · ${item.pending} ${t("pendingSingular")}`}
                  </p>
                  {item.over_quota && (
                    <p role="status" className="text-sm font-medium text-destructive">{t("inventoryOverQuota")}</p>
                  )}
                  <form
                    className="flex items-center gap-2"
                    onSubmit={(event) => {
                      event.preventDefault();
                      if (validQuantity && quantity <= item.available) {
                        consume.mutate({ itemId: item.id, quantity });
                      }
                    }}
                  >
                    <Input
                      aria-label={`${t("inventoryQuantity")} ${item.name}`}
                      type="number"
                      min="1"
                      step="1"
                      max={Math.max(item.available, 1)}
                      value={quantities[item.id] ?? "1"}
                      onChange={(event) => setQuantities((current) => ({ ...current, [item.id]: event.target.value }))}
                    />
                    <Button type="submit" disabled={!validQuantity || quantity > item.available || consume.isPending}>
                      {t("consume")}
                    </Button>
                  </form>
                </CardContent>
              </Card>
            );
          })}
        </section>
      ) : (
        <Card>
          <CardContent className="flex items-center gap-3 py-8 text-sm text-muted-foreground">
            <PackageOpen className="size-5" />{t("inventoryEmpty")}
          </CardContent>
        </Card>
      )}
    </main>
  );
}
