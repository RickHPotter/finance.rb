import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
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
  getSubscriptionDetail,
  listSubscriptions,
  transitionSubscriptionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { SubscriptionKind } from "@/types/generated/SubscriptionKind";
import type { SubscriptionLifecycleEvent } from "@/types/generated/SubscriptionLifecycleEvent";

export function SubscriptionsPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [description, setDescription] = useState("");
  const [kind, setKind] = useState<SubscriptionKind>("expense");
  const [statusFilter, setStatusFilter] = useState("");
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [detailId, setDetailId] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const subsQuery = useQuery({
    queryKey: ["subscriptions", statusFilter],
    queryFn: () => listSubscriptions(statusFilter ? { status: statusFilter } : {}),
  });

  const detailQuery = useQuery({
    queryKey: ["subscription-detail", detailId],
    queryFn: () => getSubscriptionDetail(detailId!),
    enabled: detailId !== null,
  });

  const subscriptions = Array.isArray(subsQuery.data?.subscriptions)
    ? subsQuery.data.subscriptions
    : [];

  const onErr = (err: unknown) => {
    setNotice(
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic,
    );
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createSubscriptionApi({
        description: description.trim(),
        subscription_kind: kind,
      }),
    onSuccess: () => {
      setDescription("");
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
      if (view === "new") navigate("/subscriptions");
    },
    onError: onErr,
  });

  const transitionMutation = useMutation({
    mutationFn: (p: { id: number; event: SubscriptionLifecycleEvent }) =>
      transitionSubscriptionApi(p.id, { event: p.event }),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
      void queryClient.invalidateQueries({ queryKey: ["subscription-detail", detailId] });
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
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const detail = detailQuery.data;

  if (view === "new") {
    return (
      <FormScreenShell title={t.newSubscription} backTo="/subscriptions" errorText={notice}>
        <div className="grid gap-3 md:grid-cols-3">
          <div className="space-y-1">
            <Label htmlFor="sub-desc">{t.descriptionLabel}</Label>
            <Input
              id="sub-desc"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>
          <div className="space-y-1">
            <Label htmlFor="sub-kind">Kind</Label>
            <select
              id="sub-kind"
              className="w-full rounded-md border border-border bg-background px-3 py-2 text-sm"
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
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>
            {t.subscriptionsTitle}{" "}
            <span className="text-xs font-normal text-muted-foreground">
              ({subscriptions.length})
            </span>
          </CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Filter status"
              className="rounded-md border border-border bg-background px-2 py-1 text-sm"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
            >
              <option value="">All</option>
              <option value="active">active</option>
              <option value="paused">paused</option>
              <option value="finished">finished</option>
            </select>
            {selectedIds.length > 0 && (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => bulkPauseMutation.mutate()}
              >
                Bulk Pause ({selectedIds.length})
              </Button>
            )}
            <IndexActionLink to="/subscriptions/new" label={t.newSubscription} />
          </div>
        </CardHeader>
        <CardContent className="space-y-3">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          {subscriptions.map((sub) => (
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
                  <div className="flex flex-wrap items-center gap-2 font-medium">
                    <span>{sub.description}</span>
                    <Badge variant={sub.status === "active" ? "default" : "secondary"}>
                      {sub.status}
                    </Badge>
                    <Badge variant="secondary">{sub.subscription_kind}</Badge>
                    <Badge variant="secondary">{sub.main_category_name}</Badge>
                  </div>
                  <p className="text-xs text-muted-foreground">
                    Total {formatCents(sub.price, intlLocale)} | Cash{" "}
                    {sub.cash_transactions_count} | Card {sub.card_transactions_count}
                  </p>
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button variant="outline" size="sm" onClick={() => setDetailId(sub.id)}>
                  Details
                </Button>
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
                {sub.status !== "finished" && (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "finish" })}
                  >
                    Finish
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

      <ModalDialog
        open={detailId !== null}
        title={detail ? detail.subscription.description : t.subscriptionsTitle}
        onClose={() => setDetailId(null)}
      >
        {detail ? (
          <div className="space-y-4 text-sm">
            <div className="flex flex-wrap items-center gap-2">
              <Badge>{detail.subscription.status}</Badge>
              <Badge variant="secondary">{detail.subscription.subscription_kind}</Badge>
              <Badge variant="outline">{detail.subscription.main_category_name}</Badge>
              <span className="ml-auto font-mono font-semibold">
                {formatCents(detail.subscription.price, intlLocale)}
              </span>
            </div>

            <div className="space-y-2">
              <h4 className="text-xs font-semibold uppercase text-muted-foreground">
                Attached Transactions ({detail.attached_transactions.length})
              </h4>
              {detail.attached_transactions.length === 0 ? (
                <p className="text-xs text-muted-foreground">{t.noTransactions}</p>
              ) : (
                <ul className="divide-y divide-border rounded-md border border-border text-xs">
                  {detail.attached_transactions.map((tx) => (
                    <li
                      key={`${tx.transactable_type}-${tx.transactable_id}`}
                      className="flex items-center justify-between gap-2 p-2.5"
                    >
                      <div>
                        <span className="font-medium">{tx.description}</span>{" "}
                        <span className="text-muted-foreground">
                          ({tx.transactable_type} · {tx.date})
                        </span>
                      </div>
                      <div className="flex items-center gap-2">
                        <Badge variant={tx.paid ? "secondary" : "outline"}>
                          {tx.paid ? t.paidBadge : t.unpaidBadge}
                        </Badge>
                        <span className="font-mono font-semibold">
                          {formatCents(tx.price, intlLocale)}
                        </span>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div className="flex flex-wrap justify-end gap-2">
              {detail.subscription.status === "finished" && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() =>
                    transitionMutation.mutate({
                      id: detail.subscription.id,
                      event: "reopen",
                    })
                  }
                >
                  Reopen
                </Button>
              )}
              <Button size="sm" variant="outline" onClick={() => setDetailId(null)}>
                {t.closeLabel}
              </Button>
            </div>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">Loading...</p>
        )}
      </ModalDialog>
    </div>
  );
}
