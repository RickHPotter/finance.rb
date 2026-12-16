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
  convertFiscalDraftCashApi,
  createFiscalDraftApi,
  deleteAttachmentApi,
  deleteFiscalDraftApi,
  listAttachments,
  listCashTransactions,
  listCategories,
  listFiscalDrafts,
  parseFiscalFileApi,
  parseFiscalSourceApi,
  queueOcrUploadApi,
  retryFiscalDraftOcrApi,
  uploadAttachmentApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { FiscalParseResponse } from "@/types/generated/FiscalParseResponse";

export function FiscalImportsPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const { notifyError, notifySuccess } = useNotifications();
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [sourceInput, setSourceInput] = useState("");
  const [parseResult, setParseResult] = useState<FiscalParseResponse | null>(null);
  const [duplicateConfirmNeeded, setDuplicateConfirmNeeded] = useState(false);
  const [convertCategoryId, setConvertCategoryId] = useState("");
  const [convertDate, setConvertDate] = useState("2026-12-15");
  const [selectedCashId, setSelectedCashId] = useState("");
  const [queuedFile, setQueuedFile] = useState<File | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const draftsQuery = useQuery({
    queryKey: ["fiscal-drafts"],
    queryFn: () => listFiscalDrafts(),
    refetchInterval: (query) => {
      const drafts = query.state.data?.drafts ?? [];
      return drafts.some((d) => d.status === "processing") ? 2000 : false;
    },
  });
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: () => listCategories() });
  const cashQuery = useQuery({ queryKey: ["cash-transactions"], queryFn: () => listCashTransactions() });

  const categories = categoriesQuery.data?.categories ?? [];
  const parentIds = new Set(
    categories.map((c) => c.parent_category_id).filter((id): id is number => id !== null),
  );
  const leafCategories = categories.filter((c) => !parentIds.has(c.id));
  const activeCategoryId = Number(convertCategoryId) || leafCategories[0]?.id || 0;
  const activeCashId = Number(selectedCashId) || cashQuery.data?.transactions?.[0]?.id || 0;

  const attachmentsQuery = useQuery({
    queryKey: ["attachments", "CashTransaction", activeCashId],
    queryFn: () => listAttachments("CashTransaction", activeCashId),
    enabled: activeCashId > 0,
  });

  const onErr = (err: unknown) => {
    const msg =
      err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic;
    if (err instanceof ApiClientError && err.body.error_key === "duplicate_fiscal_draft") {
      setDuplicateConfirmNeeded(true);
    }
    setNotice(msg);
    notifyError(msg);
  };

  const queueAsyncOcrMutation = useMutation({
    mutationFn: (file: File) => queueOcrUploadApi(file),
    onSuccess: (res) => {
      const msg = `Queued OCR job #${res.draft_id} (${res.status})`;
      setNotice(msg);
      notifySuccess(msg);
      setQueuedFile(null);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
    },
    onError: onErr,
  });

  const parseFileMutation = useMutation({
    mutationFn: (file: File) => parseFiscalFileApi(file),
    onSuccess: (res) => {
      setParseResult(res);
      setDuplicateConfirmNeeded(false);
      setNotice(res.lookup_required ? `Resolved NFC-e key: ${res.resolved_access_key ?? ""}` : null);
    },
    onError: onErr,
  });

  const parseSourceMutation = useMutation({
    mutationFn: () => parseFiscalSourceApi({ source: sourceInput.trim() }),
    onSuccess: (res) => {
      setParseResult(res);
      setDuplicateConfirmNeeded(false);
      setNotice(`Normalized source key: ${res.resolved_access_key ?? ""}`);
    },
    onError: onErr,
  });

  const saveDraftMutation = useMutation({
    mutationFn: (confirmed: boolean) => {
      if (!parseResult?.draft) throw new Error("missing draft");
      return createFiscalDraftApi({ draft: parseResult.draft, duplicate_confirmed: confirmed });
    },
    onSuccess: () => {
      setParseResult(null);
      setDuplicateConfirmNeeded(false);
      setNotice("Saved fiscal receipt draft.");
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      if (view === "new") navigate("/fiscal-imports");
    },
    onError: onErr,
  });

  const retryOcrMutation = useMutation({
    mutationFn: (id: number) => retryFiscalDraftOcrApi(id),
    onSuccess: () => {
      setNotice("OCR retry completed.");
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
    },
    onError: onErr,
  });

  const convertCashMutation = useMutation({
    mutationFn: (draftId: number) =>
      convertFiscalDraftCashApi(draftId, {
        category_id: activeCategoryId,
        date: convertDate,
        attach_line_items: true,
      }),
    onSuccess: (res) => {
      setNotice(`Created ${res.transactable_type} #${res.transactable_id} (${res.line_items_count} line items).`);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      void queryClient.invalidateQueries({ queryKey: ["cash-transactions"] });
    },
    onError: onErr,
  });

  const deleteDraftMutation = useMutation({
    mutationFn: (id: number) => deleteFiscalDraftApi(id),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
    },
    onError: onErr,
  });

  const uploadAttachmentMutation = useMutation({
    mutationFn: (file: File) => uploadAttachmentApi("CashTransaction", activeCashId, file),
    onSuccess: () => {
      setNotice("Uploaded receipt attachment.");
      void queryClient.invalidateQueries({ queryKey: ["attachments", "CashTransaction", activeCashId] });
    },
    onError: onErr,
  });

  const deleteAttachmentMutation = useMutation({
    mutationFn: (id: number) => deleteAttachmentApi(id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["attachments", "CashTransaction", activeCashId] });
    },
    onError: onErr,
  });

  const parsedDraft = parseResult?.draft ?? null;

  if (view === "new") {
    return (
      <FormScreenShell title={t.newFiscalImport} backTo="/fiscal-imports" errorText={notice}>
        <div className="space-y-4">
          <div className="grid gap-4 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="fiscal-file-upload">Upload NF-e XML, PDF, or Receipt Image</Label>
              <Input
                id="fiscal-file-upload"
                type="file"
                accept=".xml,.pdf,.jpg,.jpeg,.png,.tiff,.tif,.heic"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) {
                    setQueuedFile(f);
                    parseFileMutation.mutate(f);
                  }
                }}
              />
              {queuedFile && (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={queueAsyncOcrMutation.isPending}
                  onClick={() => queueAsyncOcrMutation.mutate(queuedFile)}
                >
                  {t.queueAsyncOcr}
                </Button>
              )}
            </div>
            <div className="space-y-1">
              <Label htmlFor="fiscal-source-input">NFC-e Access Key or QR URL</Label>
              <div className="flex gap-2">
                <Input
                  id="fiscal-source-input"
                  placeholder="44-digit key or SEFAZ QR URL"
                  value={sourceInput}
                  onChange={(e) => setSourceInput(e.target.value)}
                />
                <Button
                  variant="secondary"
                  disabled={!sourceInput.trim() || parseSourceMutation.isPending}
                  onClick={() => parseSourceMutation.mutate()}
                >
                  Parse Source
                </Button>
              </div>
            </div>
          </div>

          {parseResult?.duplicate_transaction && (
            <Badge variant="destructive">Duplicate Fiscal Link Detected</Badge>
          )}

          {parsedDraft && (
            <div className="space-y-3 rounded-md border border-border p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-medium">
                  <span>{parsedDraft.issuer ?? "Parsed Receipt"}</span>
                  <Badge variant="secondary">{parsedDraft.source}</Badge>
                  {parseResult?.ocr_review && (
                    <Badge variant="outline">
                      OCR items: {parseResult.ocr_review.field_confidences.items}
                    </Badge>
                  )}
                </div>
                <span className="font-mono text-sm">
                  Total {formatCents(parsedDraft.total_cents)}
                  {parsedDraft.discount_cents > 0 && ` | Discount ${formatCents(parsedDraft.discount_cents)}`}
                </span>
              </div>
              <div className="space-y-1 text-xs">
                {parsedDraft.items.map((item, idx) => (
                  <div key={idx} className="flex items-center justify-between">
                    <span>
                      {item.description}{" "}
                      {item.confidence && <Badge variant="secondary">{item.confidence}</Badge>}
                    </span>
                    <span className="font-mono">{formatCents(item.price_cents)}</span>
                  </div>
                ))}
              </div>
              <div className="flex gap-2">
                <Button onClick={() => saveDraftMutation.mutate(false)}>Save Fiscal Draft</Button>
                {duplicateConfirmNeeded && (
                  <Button variant="secondary" onClick={() => saveDraftMutation.mutate(true)}>
                    Confirm Duplicate Draft
                  </Button>
                )}
              </div>
            </div>
          )}
        </div>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <div>
            <CardTitle>{t.fiscalImportsTitle}</CardTitle>
            <p className="text-xs text-muted-foreground">{t.fiscalDraftsTitle}</p>
          </div>
          <IndexActionLink to="/fiscal-imports/new" label={t.newFiscalImport} />
        </CardHeader>
        <CardContent className="space-y-4">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          <div className="grid gap-3 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="draft-convert-cat">Conversion Leaf Category</Label>
              <select
                id="draft-convert-cat"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={activeCategoryId || ""}
                onChange={(e) => setConvertCategoryId(e.target.value)}
              >
                {leafCategories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.category_name}
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="draft-convert-date">Conversion Date</Label>
              <Input
                id="draft-convert-date"
                type="date"
                value={convertDate}
                onChange={(e) => setConvertDate(e.target.value)}
              />
            </div>
          </div>

          <div className="space-y-2">
            {(draftsQuery.data?.drafts ?? []).map((draft) => {
              const p = draft.payload as Record<string, unknown>;
              const issuer = typeof p.issuer === "string" ? p.issuer : `Draft #${draft.id}`;
              const total = typeof p.total_cents === "number" ? p.total_cents : 0;
              return (
                <div
                  key={draft.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
                >
                  <div>
                    <div className="flex items-center gap-2 font-medium">
                      <span>{issuer}</span>
                      <Badge variant={draft.status === "ready" ? "default" : "destructive"}>
                        {draft.status}
                      </Badge>
                    </div>
                    <p className="text-xs text-muted-foreground">
                      Total {formatCents(total)}
                      {draft.ocr_error ? ` | Error: ${draft.ocr_error}` : ""}
                    </p>
                  </div>
                  <div className="flex gap-2">
                    {draft.status === "failed" && (
                      <Button variant="secondary" size="sm" onClick={() => retryOcrMutation.mutate(draft.id)}>
                        Retry OCR
                      </Button>
                    )}
                    {draft.status === "ready" && activeCategoryId > 0 && (
                      <Button size="sm" onClick={() => convertCashMutation.mutate(draft.id)}>
                        Convert to Cash
                      </Button>
                    )}
                    <Button variant="outline" size="sm" onClick={() => deleteDraftMutation.mutate(draft.id)}>
                      {t.deleteItem}
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t.receiptAttachmentsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-3 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="att-cash-select">Cash Transaction</Label>
              <select
                id="att-cash-select"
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
            <div className="space-y-1">
              <Label htmlFor="att-file-upload">Attach Receipt File</Label>
              <Input
                id="att-file-upload"
                type="file"
                disabled={activeCashId === 0}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) uploadAttachmentMutation.mutate(f);
                }}
              />
            </div>
          </div>

          <div className="space-y-2">
            {(attachmentsQuery.data?.attachments ?? []).map((att) => (
              <div
                key={att.id}
                className="flex items-center justify-between rounded border border-border p-3 text-sm"
              >
                <div className="flex items-center gap-2">
                  <span className="font-medium">{att.filename}</span>
                  {att.content_type && <Badge variant="secondary">{att.content_type}</Badge>}
                  <span className="text-xs text-muted-foreground">{att.byte_size} bytes</span>
                </div>
                <Button variant="outline" size="sm" onClick={() => deleteAttachmentMutation.mutate(att.id)}>
                  {t.deleteItem}
                </Button>
              </div>
            ))}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
