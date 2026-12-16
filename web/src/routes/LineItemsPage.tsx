import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  listCashTransactions,
  listCategories,
  listEntities,
  listLineItems,
  replaceLineItemsApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { FriendNotificationIntent } from "@/types/generated/FriendNotificationIntent";
import type { LineItemKind } from "@/types/generated/LineItemKind";

interface DraftItem {
  description: string;
  item_kind: LineItemKind;
  price: string;
  category_id: string;
  entity_id: string;
  intent: "" | FriendNotificationIntent;
}

export function LineItemsPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [selectedCashId, setSelectedCashId] = useState("");
  const [drafts, setDrafts] = useState<DraftItem[]>([
    { description: "", item_kind: "product", price: "-1000", category_id: "", entity_id: "", intent: "" },
  ]);
  const [notice, setNotice] = useState<string | null>(null);

  const cashQuery = useQuery({ queryKey: ["cash-transactions"], queryFn: () => listCashTransactions() });
  const catQuery = useQuery({ queryKey: ["categories"], queryFn: () => listCategories() });
  const entQuery = useQuery({ queryKey: ["entities"], queryFn: () => listEntities() });

  const activeCashId = Number(selectedCashId) || cashQuery.data?.transactions?.[0]?.id || 0;
  const lineItemsQuery = useQuery({
    queryKey: ["line-items", "CashTransaction", activeCashId],
    queryFn: () => listLineItems("CashTransaction", activeCashId),
    enabled: activeCashId > 0,
  });

  const saveMutation = useMutation({
    mutationFn: () =>
      replaceLineItemsApi({
        transactable_type: "CashTransaction",
        transactable_id: activeCashId,
        items: drafts.map((d) => ({
          description: d.description,
          item_kind: d.item_kind,
          price: Number(d.price),
          category_id: d.category_id ? Number(d.category_id) : null,
          entity_id: d.entity_id ? Number(d.entity_id) : null,
          friend_notification_intent: d.intent || undefined,
        })),
      }),
    onSuccess: () => {
      setNotice("Saved line items.");
      void queryClient.invalidateQueries({
        queryKey: ["line-items", "CashTransaction", activeCashId],
      });
      if (view === "new") navigate("/line-items");
    },
    onError: (err) => {
      setNotice(err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic);
    },
  });

  if (view === "new") {
    return (
      <FormScreenShell title={t.newLineItems} backTo="/line-items" errorText={notice}>
        <div className="space-y-4">
          <div className="space-y-1">
            <Label htmlFor="li-cash-select">Cash Transaction</Label>
            <select
              id="li-cash-select"
              className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              value={activeCashId || ""}
              onChange={(e) => setSelectedCashId(e.target.value)}
            >
              {(cashQuery.data?.transactions ?? []).map((tx) => (
                <option key={tx.id} value={tx.id}>
                  {tx.description} ({formatCents(tx.price)})
                </option>
              ))}
            </select>
          </div>

          <div className="space-y-2">
            {drafts.map((d, idx) => (
              <div key={idx} className="grid gap-2 rounded border border-border p-3 md:grid-cols-6">
                <Input
                  placeholder="Description"
                  value={d.description}
                  onChange={(e) =>
                    setDrafts((prev) => prev.map((x, i) => (i === idx ? { ...x, description: e.target.value } : x)))
                  }
                />
                <select
                  className="rounded-md border border-input bg-background px-2 py-1 text-sm"
                  value={d.item_kind}
                  onChange={(e) =>
                    setDrafts((prev) =>
                      prev.map((x, i) =>
                        i === idx
                          ? { ...x, item_kind: e.target.value === "discount" ? "discount" : "product" }
                          : x,
                      ),
                    )
                  }
                >
                  <option value="product">product</option>
                  <option value="discount">discount</option>
                </select>
                <Input
                  type="number"
                  value={d.price}
                  onChange={(e) =>
                    setDrafts((prev) => prev.map((x, i) => (i === idx ? { ...x, price: e.target.value } : x)))
                  }
                />
                <select
                  className="rounded-md border border-input bg-background px-2 py-1 text-sm"
                  value={d.category_id}
                  onChange={(e) =>
                    setDrafts((prev) => prev.map((x, i) => (i === idx ? { ...x, category_id: e.target.value } : x)))
                  }
                >
                  <option value="">Category...</option>
                  {(catQuery.data?.categories ?? [])
                    .filter((c) => c.subcategories_count === 0)
                    .map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.category_name}
                      </option>
                    ))}
                </select>
                <select
                  className="rounded-md border border-input bg-background px-2 py-1 text-sm"
                  value={d.entity_id}
                  onChange={(e) =>
                    setDrafts((prev) => prev.map((x, i) => (i === idx ? { ...x, entity_id: e.target.value } : x)))
                  }
                >
                  <option value="">Entity (optional)...</option>
                  {(entQuery.data?.entities ?? []).map((en) => (
                    <option key={en.id} value={en.id}>
                      {en.entity_name}
                    </option>
                  ))}
                </select>
                <select
                  className="rounded-md border border-input bg-background px-2 py-1 text-sm"
                  value={d.intent}
                  onChange={(e) =>
                    setDrafts((prev) =>
                      prev.map((x, i) =>
                        i === idx
                          ? {
                              ...x,
                              intent:
                                e.target.value === "loan" || e.target.value === "reimbursement"
                                  ? e.target.value
                                  : "",
                            }
                          : x,
                      ),
                    )
                  }
                >
                  <option value="">No intent</option>
                  <option value="loan">loan</option>
                  <option value="reimbursement">reimbursement</option>
                </select>
              </div>
            ))}
          </div>

          <div className="flex gap-2">
            <Button
              variant="secondary"
              onClick={() =>
                setDrafts((p) => [
                  ...p,
                  { description: "", item_kind: "product", price: "0", category_id: "", entity_id: "", intent: "" },
                ])
              }
            >
              Add Line
            </Button>
            <Button disabled={activeCashId === 0 || saveMutation.isPending} onClick={() => saveMutation.mutate()}>
              Save Line Items
            </Button>
          </div>
        </div>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>
            {t.lineItemsTitle}{" "}
            <span className="text-xs font-normal text-muted-foreground">
              ({lineItemsQuery.data?.line_items.length ?? 0})
            </span>
          </CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Cash Transaction"
              className="rounded-md border border-input bg-background px-3 py-1.5 text-sm"
              value={activeCashId || ""}
              onChange={(e) => setSelectedCashId(e.target.value)}
            >
              {(cashQuery.data?.transactions ?? []).map((tx) => (
                <option key={tx.id} value={tx.id}>
                  {tx.description} ({formatCents(tx.price)})
                </option>
              ))}
            </select>
            <IndexActionLink to="/line-items/new" label={t.newLineItems} />
          </div>
        </CardHeader>
        <CardContent className="space-y-2">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          {(lineItemsQuery.data?.line_items ?? []).map((li) => (
            <div key={li.id} className="flex items-center justify-between rounded border border-border p-3 text-sm">
              <div className="flex items-center gap-2">
                <Badge variant={li.item_kind === "discount" ? "secondary" : "default"}>{li.item_kind}</Badge>
                <span className="font-medium">{li.description}</span>
                {li.category_name && <Badge variant="secondary">{li.category_name}</Badge>}
                {li.friend_notification_intent && <Badge variant="secondary">{li.friend_notification_intent}</Badge>}
              </div>
              <span className="font-mono">{formatCents(li.price)}</span>
            </div>
          ))}
        </CardContent>
      </Card>
    </div>
  );
}
