import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  createUserBankAccountApi,
  createUserCardApi,
  listBanks,
  listCardReferences,
  listCards,
  listUserBankAccounts,
  listUserCards,
  mergeCardReferencesApi,
  setUserBankAccountActiveApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { ReferenceMergeMode } from "@/types/generated/ReferenceMergeMode";

export function CardsAccountsPage({
  section = "all",
}: {
  section?: "all" | "accounts" | "cards";
} = {}) {
  const showAccounts = section === "all" || section === "accounts";
  const showCards = section === "all" || section === "cards";
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const [accBankId, setAccBankId] = useState("");
  const [accName, setAccName] = useState("");
  const [cardId, setCardId] = useState("");
  const [cardName, setCardName] = useState("");
  const [cardKind, setCardKind] = useState<"credit" | "prepaid" | "debit">("credit");
  const [dueDay, setDueDay] = useState("10");
  const [closingDays, setClosingDays] = useState("7");
  const [creditLimitCents, setCreditLimitCents] = useState(500000);
  const [debitBankAccId, setDebitBankAccId] = useState("");
  const [refCardId, setRefCardId] = useState<number | null>(null);
  const [srcMonthYear, setSrcMonthYear] = useState("2027-02");
  const [dstMonthYear, setDstMonthYear] = useState("2027-03");
  const [mergeMode, setMergeMode] = useState<ReferenceMergeMode>("combine_into_target");
  const [errorText, setErrorText] = useState<string | null>(null);

  const banksQuery = useQuery({ queryKey: ["banks"], queryFn: listBanks });
  const cardsCatalogQuery = useQuery({ queryKey: ["cards"], queryFn: listCards });
  const accountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
  });
  const userCardsQuery = useQuery({ queryKey: ["user_cards"], queryFn: listUserCards });

  const banks = Array.isArray(banksQuery.data) ? banksQuery.data : [];
  const cardsCatalog = Array.isArray(cardsCatalogQuery.data) ? cardsCatalogQuery.data : [];
  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const userCards = Array.isArray(userCardsQuery.data) ? userCardsQuery.data : [];

  const effectiveRefCardId =
    refCardId ?? userCards.find((c) => c.card_kind === "credit")?.id ?? null;

  const referencesQuery = useQuery({
    queryKey: ["card_references", effectiveRefCardId],
    queryFn: () => listCardReferences(effectiveRefCardId!),
    enabled: effectiveRefCardId !== null,
  });
  const references = Array.isArray(referencesQuery.data) ? referencesQuery.data : [];

  const handleApiError = (err: unknown) => {
    if (err instanceof ApiClientError) {
      setErrorText(translateErrorKey(locale, err.body.error_key));
    } else {
      setErrorText(translateErrorKey(locale));
    }
  };

  const createAccMutation = useMutation({
    mutationFn: () =>
      createUserBankAccountApi({
        bank_id: Number(accBankId || banks[0]?.id),
        name: accName.trim(),
        initial_balance: 0,
      }),
    onSuccess: async () => {
      setErrorText(null);
      setAccName("");
      await queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] });
    },
    onError: handleApiError,
  });

  const createCardMutation = useMutation({
    mutationFn: () =>
      createUserCardApi({
        card_id: Number(cardId || cardsCatalog[0]?.id),
        name: cardName.trim() || undefined,
        card_kind: cardKind,
        due_date_day: cardKind === "credit" ? Number(dueDay) : undefined,
        days_until_due_date: cardKind === "credit" ? Number(closingDays) : undefined,
        min_spend: cardKind === "credit" ? 0 : undefined,
        credit_limit: cardKind === "credit" ? Math.abs(creditLimitCents) : undefined,
        user_bank_account_id:
          cardKind === "debit" && debitBankAccId ? Number(debitBankAccId) : undefined,
      }),
    onSuccess: async () => {
      setErrorText(null);
      setCardName("");
      await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
    },
    onError: handleApiError,
  });

  const mergeMutation = useMutation({
    mutationFn: () => {
      const [sy, sm] = srcMonthYear.split("-").map(Number);
      const [ty, tm] = dstMonthYear.split("-").map(Number);
      return mergeCardReferencesApi(effectiveRefCardId!, {
        source_year: sy,
        source_month: sm,
        target_year: ty,
        target_month: tm,
        merge_mode: mergeMode,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["card_references", effectiveRefCardId] });
    },
    onError: handleApiError,
  });

  const handleCreateAcc = (e: FormEvent) => {
    e.preventDefault();
    if (accName.trim()) createAccMutation.mutate();
  };

  const handleCreateCard = (e: FormEvent) => {
    e.preventDefault();
    createCardMutation.mutate();
  };

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-4 py-8">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      {showAccounts && (
        <Card>
          <CardHeader>
            <CardTitle>{t.bankAccountsTitle}</CardTitle>
          </CardHeader>
          <CardContent className="space-y-4">
            <form className="flex flex-wrap gap-2" onSubmit={handleCreateAcc}>
              <select
                className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
                value={accBankId || banks[0]?.id || ""}
                onChange={(e) => setAccBankId(e.target.value)}
              >
                {banks.map((b) => (
                  <option key={b.id} value={b.id}>
                    {b.bank_name}
                  </option>
                ))}
              </select>
              <Input
                className="max-w-xs"
                placeholder={t.bankAccountLabel}
                value={accName}
                onChange={(e) => setAccName(e.target.value)}
                required
              />
              <Button type="submit">{t.createAccount}</Button>
            </form>

            <ul className="divide-y divide-border rounded-md border border-border text-sm">
              {accounts.map((acc) => (
                <li key={acc.id} className="flex items-center justify-between p-3">
                  <div>
                    <span className="font-medium">{acc.name ?? `#${acc.id}`}</span>
                    <span className="ml-2 text-xs text-muted-foreground">
                      {formatCents(acc.balance, intlLocale)}
                    </span>
                  </div>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      void setUserBankAccountActiveApi(acc.id, !acc.active)
                        .then(() =>
                          queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] }),
                        )
                        .catch(handleApiError);
                    }}
                  >
                    {acc.active ? "Active" : "Inactive"}
                  </Button>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      )}

      {showCards && (
        <Card>
        <CardHeader>
          <CardTitle>{t.userCardsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="grid gap-3 sm:grid-cols-4" onSubmit={handleCreateCard}>
            <select
              className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
              value={cardId || cardsCatalog[0]?.id || ""}
              onChange={(e) => setCardId(e.target.value)}
            >
              {cardsCatalog.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.card_name}
                </option>
              ))}
            </select>
            <Input
              placeholder={t.cardLabel}
              value={cardName}
              onChange={(e) => setCardName(e.target.value)}
            />
            <select
              aria-label={t.cardKindLabel}
              className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
              value={cardKind}
              onChange={(e) => setCardKind(e.target.value as "credit" | "prepaid" | "debit")}
            >
              <option value="credit">credit</option>
              <option value="prepaid">prepaid</option>
              <option value="debit">debit</option>
            </select>
            {cardKind === "credit" && (
              <>
                <Input type="number" value={dueDay} onChange={(e) => setDueDay(e.target.value)} />
                <Input
                  type="number"
                  value={closingDays}
                  onChange={(e) => setClosingDays(e.target.value)}
                />
                <CurrencyInput
                  id="card-credit-limit"
                  label={t.amountLabel}
                  valueCents={creditLimitCents}
                  onChangeCents={setCreditLimitCents}
                />
              </>
            )}
            {cardKind === "debit" && (
              <select
                className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
                value={debitBankAccId}
                onChange={(e) => setDebitBankAccId(e.target.value)}
              >
                <option value="">{t.bankAccountLabel}</option>
                {accounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name ?? `#${a.id}`}
                  </option>
                ))}
              </select>
            )}
            <Button type="submit">{t.createCard}</Button>
          </form>

          <ul className="divide-y divide-border rounded-md border border-border text-sm">
            {userCards.map((card) => (
              <li key={card.id} className="flex items-center justify-between p-3">
                <div className="flex items-center gap-2">
                  <span className="font-medium">{card.name}</span>
                  <Badge variant="outline">{card.card_kind}</Badge>
                </div>
                {card.card_kind === "credit" && (
                  <Button size="sm" variant="outline" onClick={() => setRefCardId(card.id)}>
                    {t.referencesTitle}
                  </Button>
                )}
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
      )}

      {showCards && effectiveRefCardId !== null && (
        <Card>
          <CardHeader>
            <CardTitle>{t.referencesTitle}</CardTitle>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="flex flex-wrap items-end gap-2">
              <div className="space-y-1">
                <Label htmlFor="ref-src">Source</Label>
                <Input
                  id="ref-src"
                  value={srcMonthYear}
                  onChange={(e) => setSrcMonthYear(e.target.value)}
                />
              </div>
              <div className="space-y-1">
                <Label htmlFor="ref-dst">Target</Label>
                <Input
                  id="ref-dst"
                  value={dstMonthYear}
                  onChange={(e) => setDstMonthYear(e.target.value)}
                />
              </div>
              <select
                className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
                value={mergeMode}
                onChange={(e) => setMergeMode(e.target.value as ReferenceMergeMode)}
              >
                <option value="combine_into_target">combine_into_target</option>
                <option value="reallocate_installments">reallocate_installments</option>
              </select>
              <Button onClick={() => mergeMutation.mutate()}>{t.mergeReferences}</Button>
            </div>
            <ul className="divide-y divide-border rounded-md border border-border text-xs">
              {references.map((r) => (
                <li key={r.id} className="flex items-center justify-between p-2">
                  <span>
                    {String(r.month).padStart(2, "0")}/{r.year}
                  </span>
                  <span>
                    Close: {r.reference_closing_date} · Due: {r.reference_date}
                  </span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      )}
    </main>
  );
}
