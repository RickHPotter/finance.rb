import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  bulkUpdateSubscriptionsApi,
  createSubscriptionApi,
  deleteSubscriptionApi,
  listSubscriptions,
  transitionSubscriptionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { SubscriptionKind } from "@/types/generated/SubscriptionKind";
import type { SubscriptionLifecycleEvent } from "@/types/generated/SubscriptionLifecycleEvent";

export function SubscriptionsPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();

  const [description, setDescription] = useState("");
  const [kind, setKind] = useState<SubscriptionKind>("expense");
  const [statusFilter, setStatusFilter] = useState("");
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [notice, setNotice] = useState<string | null>(null);

  const subsQuery = useQuery({
    queryKey: ["subscriptions", statusFilter],
    queryFn: () => listSubscriptions(statusFilter ? { status: statusFilter } : {}),
  });

  const onErr = (err: unknown) => {
    setNotice(err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic);
  };

  const createMutation = useMutation({
    mutationFn: () => createSubscriptionApi({ description: description.trim(), subscription_kind: kind }),
    onSuccess: () => {
      setDescription("");
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
    },
    onError: onErr,
  });

  const transitionMutation = useMutation({
    mutationFn: (p: { id: number; event: SubscriptionLifecycleEvent }) =>
      transitionSubscriptionApi(p.id, { event: p.event }),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
    },
    onError: onErr,
  });

  const bulkPauseMutation = useMutation({
    mutationFn: () =>
      bulkUpdateSubscriptionsApi({ ids: selectedIds, action: "status", value: "pause" }),
    onSuccess: (res) => {
      setSelectedIds([]);
      setNotice(`Updated ${res.updated_count} subscription(s).`);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
    },
    onError: onErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteSubscriptionApi(id),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
    },
    onError: onErr,
  });

  const toggleSelection = (id: number) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t.subscriptionsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          <div className="grid gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="sub-desc">{t.descriptionLabel}</Label>
              <Input id="sub-desc" value={description} onChange={(e) => setDescription(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label htmlFor="sub-kind">Kind</Label>
              <select
                id="sub-kind"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={kind}
                onChange={(e) => setKind(e.target.value === "income" ? "income" : "expense")}
              >
                <option value="expense">expense</option>
                <option value="income">income</option>
              </select>
            </div>
            <div className="flex items-end">
              <Button disabled={!description.trim()} onClick={() => createMutation.mutate()}>
                Create Subscription
              </Button>
            </div>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="flex flex-row items-center justify-between">
          <CardTitle>Subscriptions ({subsQuery.data?.subscriptions.length ?? 0})</CardTitle>
          <div className="flex items-center gap-2">
            <select
              aria-label="Filter status"
              className="rounded-md border border-input bg-background px-2 py-1 text-sm"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
            >
              <option value="">All</option>
              <option value="active">active</option>
              <option value="paused">paused</option>
              <option value="finished">finished</option>
            </select>
            {selectedIds.length > 0 && (
              <Button variant="secondary" size="sm" onClick={() => bulkPauseMutation.mutate()}>
                Bulk Pause ({selectedIds.length})
              </Button>
            )}
          </div>
        </CardHeader>
        <CardContent className="space-y-3">
          {(subsQuery.data?.subscriptions ?? []).map((sub) => (
            <div
              key={sub.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
            >
              <div className="flex items-center gap-3">
                <input
                  type="checkbox"
                  checked={selectedIds.includes(sub.id)}
                  onChange={() => toggleSelection(sub.id)}
                />
                <div>
                  <div className="flex items-center gap-2 font-medium">
                    <span>{sub.description}</span>
                    <Badge variant={sub.status === "active" ? "default" : "secondary"}>{sub.status}</Badge>
                    <Badge variant="secondary">{sub.subscription_kind}</Badge>
                    <Badge variant="secondary">{sub.main_category_name}</Badge>
                  </div>
                  <p className="text-xs text-muted-foreground">
                    Total {formatCents(sub.price)} | Cash {sub.cash_transactions_count} | Card{" "}
                    {sub.card_transactions_count}
                  </p>
                </div>
              </div>
              <div className="flex gap-2">
                {sub.status === "active" && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "pause" })}
                  >
                    Pause
                  </Button>
                )}
                {sub.status === "paused" && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "resume" })}
                  >
                    Resume
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={() => deleteMutation.mutate(sub.id)}>
                  {t.deleteItem}
                </Button>
              </div>
            </div>
          ))}
        </CardContent>
      </Card>
    </div>
  );
}
