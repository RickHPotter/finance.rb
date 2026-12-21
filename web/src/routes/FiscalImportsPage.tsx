import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, Camera, ChevronDown, ChevronUp, CreditCard, ExternalLink, FileText, RefreshCw, Trash2, Upload, Wallet, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { FormScreenShell, IndexActionLink, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  convertFiscalDraftCardApi,
  convertFiscalDraftCashApi,
  createFiscalDraftApi,
  deleteAttachmentApi,
  deleteFiscalDraftApi,
  listAttachments,
  listCashTransactions,
  listCategories,
  listEntities,
  listFiscalDrafts,
  listUserCards,
  parseFiscalFileApi,
  parseFiscalSourceApi,
  queueOcrUploadApi,
  retryFiscalDraftOcrApi,
  uploadAttachmentApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { FiscalParseResponse } from "@/types/generated/FiscalParseResponse";

interface DraftItemSummary {
  description?: string;
  price_cents?: number;
  confidence?: string;
}

function asDraftItems(raw: unknown): DraftItemSummary[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((item): item is DraftItemSummary => Boolean(item && typeof item === "object"));
}

export function FiscalImportsPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const { notifyError, notifySuccess } = useNotifications();
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [fiscalState, setFiscalState] = useState<"goias" | "parana">("goias");
  const [sourceInput, setSourceInput] = useState("");
  const [parseResult, setParseResult] = useState<FiscalParseResponse | null>(null);
  const [duplicateConfirmNeeded, setDuplicateConfirmNeeded] = useState(false);
  const [convertCategoryId, setConvertCategoryId] = useState("");
  const [convertEntityId, setConvertEntityId] = useState("");
  const [convertCardId, setConvertCardId] = useState("");
  const [convertInstallments, setConvertInstallments] = useState("1");
  const [convertDate, setConvertDate] = useState(() => todayIsoDate());
  const [expandedDraftIds, setExpandedDraftIds] = useState<Record<number, boolean>>({});
  const [selectedCashId, setSelectedCashId] = useState("");
  const [queuedFile, setQueuedFile] = useState<File | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [cameraOpen, setCameraOpen] = useState(false);
  const [cameraError, setCameraError] = useState<string | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);

  const stopCamera = () => {
    if (streamRef.current) {
      for (const track of streamRef.current.getTracks()) {
        track.stop();
      }
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
    setCameraOpen(false);
  };

  useEffect(() => stopCamera, []);

  const startCamera = async () => {
    setCameraError(null);
    if (typeof navigator === "undefined" || !navigator.mediaDevices?.getUserMedia) {
      setCameraError(
        isPt
          ? "Câmera indisponível neste navegador/dispositivo."
          : "Camera is not available on this browser or device.",
      );
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: "environment" },
      });
      streamRef.current = stream;
      setCameraOpen(true);
      requestAnimationFrame(() => {
        if (videoRef.current) {
          videoRef.current.srcObject = stream;
        }
      });
    } catch {
      setCameraError(
        isPt
          ? "Não foi possível acessar a câmera. Verifique as permissões."
          : "Could not access the camera. Check browser permissions.",
      );
    }
  };

  const draftsQuery = useQuery({
    queryKey: ["fiscal-drafts"],
    queryFn: () => listFiscalDrafts(),
    refetchInterval: (query) => {
      const drafts = query.state.data?.drafts ?? [];
      return drafts.some((d) => d.status === "processing") ? 2000 : false;
    },
  });
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: () => listCategories() });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: () => listEntities() });
  const userCardsQuery = useQuery({ queryKey: ["user_cards"], queryFn: () => listUserCards() });
  const cashQuery = useQuery({ queryKey: ["cash-transactions"], queryFn: () => listCashTransactions() });

  const categories = categoriesQuery.data?.categories ?? [];
  const entities = entitiesQuery.data?.entities ?? [];
  const userCards = (Array.isArray(userCardsQuery.data) ? userCardsQuery.data : []).filter((c) => c.active);
  const parentIds = new Set(
    categories.map((c) => c.parent_category_id).filter((id): id is number => id !== null),
  );
  const leafCategories = categories.filter((c) => !parentIds.has(c.id));
  const activeCategoryId = Number(convertCategoryId) || leafCategories[0]?.id || 0;
  const activeCardId = Number(convertCardId) || userCards[0]?.id || 0;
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
      const msg = isPt
        ? `Job OCR #${res.draft_id} na fila (${res.status})`
        : `Queued OCR job #${res.draft_id} (${res.status})`;
      setNotice(msg);
      notifySuccess(msg);
      setQueuedFile(null);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      if (view === "new") navigate("/fiscal-imports");
    },
    onError: onErr,
  });

  const parseFileMutation = useMutation({
    mutationFn: (file: File) => parseFiscalFileApi(file),
    onSuccess: (res) => {
      setParseResult(res);
      setDuplicateConfirmNeeded(false);
      setNotice(
        res.lookup_required
          ? `${isPt ? "Chave NFC-e resolvida" : "Resolved NFC-e key"}: ${res.resolved_access_key ?? ""}`
          : null,
      );
    },
    onError: onErr,
  });

  const parseSourceMutation = useMutation({
    mutationFn: () => parseFiscalSourceApi({ source: sourceInput.trim() }),
    onSuccess: (res) => {
      setParseResult(res);
      setDuplicateConfirmNeeded(false);
      setNotice(
        `${isPt ? "Chave normalizada" : "Normalized source key"}: ${res.resolved_access_key ?? ""}`,
      );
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
      const msg = isPt ? "Rascunho fiscal salvo." : "Saved fiscal receipt draft.";
      setNotice(msg);
      notifySuccess(msg);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      if (view === "new") navigate("/fiscal-imports");
    },
    onError: onErr,
  });

  const retryOcrMutation = useMutation({
    mutationFn: (id: number) => retryFiscalDraftOcrApi(id),
    onSuccess: () => {
      const msg = isPt ? "Nova tentativa OCR concluída." : "OCR retry completed.";
      setNotice(msg);
      notifySuccess(msg);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
    },
    onError: onErr,
  });

  const convertCashMutation = useMutation({
    mutationFn: (draftId: number) =>
      convertFiscalDraftCashApi(draftId, {
        category_id: activeCategoryId,
        date: convertDate,
        installments_count: Math.max(1, Number(convertInstallments) || 1),
        entity_id: convertEntityId ? Number(convertEntityId) : null,
        attach_line_items: true,
      }),
    onSuccess: (res) => {
      const msg = `Created ${res.transactable_type} #${res.transactable_id} (${res.line_items_count} line items).`;
      setNotice(msg);
      notifySuccess(msg);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      void queryClient.invalidateQueries({ queryKey: ["cash-transactions"] });
      navigate(`/cash/${res.transactable_id}`);
    },
    onError: onErr,
  });

  const convertCardMutation = useMutation({
    mutationFn: (draftId: number) =>
      convertFiscalDraftCardApi(draftId, {
        category_id: activeCategoryId,
        date: convertDate,
        installments_count: Math.max(1, Number(convertInstallments) || 1),
        user_card_id: activeCardId || null,
        entity_id: convertEntityId ? Number(convertEntityId) : null,
        attach_line_items: true,
      }),
    onSuccess: (res) => {
      const msg = `Created ${res.transactable_type} #${res.transactable_id} (${res.line_items_count} line items).`;
      setNotice(msg);
      notifySuccess(msg);
      void queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      void queryClient.invalidateQueries({ queryKey: ["card_installments"] });
      navigate(`/card-transactions/${res.transactable_id}`);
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
      const msg = isPt ? "Comprovante anexado." : "Uploaded receipt attachment.";
      setNotice(msg);
      notifySuccess(msg);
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
  const sourcePlaceholder =
    fiscalState === "goias"
      ? isPt
        ? "Chave de 44 dígitos ou URL SEFAZ-GO"
        : "44-digit access key or SEFAZ-GO URL"
      : isPt
        ? "Chave de 44 dígitos ou URL SEFAZ-PR"
        : "44-digit access key or SEFAZ-PR URL";

  if (view === "new") {
    return (
      <FormScreenShell title={t.newFiscalImport} backTo="/fiscal-imports" errorText={notice}>
        <div className="space-y-4">
          <div className="rounded-lg border border-sky-300 bg-sky-50/70 p-4 dark:border-sky-700/60 dark:bg-slate-900/50">
            <p className="text-xs text-slate-600 dark:text-slate-400">
              {isPt
                ? "Envie um XML de NF-e/NFC-e, PDF ou foto do cupom, use a câmera ou informe a chave de acesso / URL do QR code."
                : "Upload an NF-e/NFC-e XML, PDF, or receipt photo, scan with the camera, or paste an access key / QR URL."}
            </p>

            <div className="mt-3 grid gap-4 md:grid-cols-[minmax(0,1fr)_auto] md:items-end">
              <div className="space-y-1.5">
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
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {queuedFile && (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={queueAsyncOcrMutation.isPending}
                    onClick={() => queueAsyncOcrMutation.mutate(queuedFile)}
                  >
                    <Upload className="mr-1.5 h-3.5 w-3.5" />
                    {t.queueAsyncOcr}
                  </Button>
                )}
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => (cameraOpen ? stopCamera() : void startCamera())}
                >
                  {cameraOpen ? <X className="mr-1.5 h-3.5 w-3.5" /> : <Camera className="mr-1.5 h-3.5 w-3.5" />}
                  {cameraOpen
                    ? isPt
                      ? "Fechar câmera"
                      : "Cancel camera"
                    : isPt
                      ? "Escanear câmera"
                      : "Scan camera"}
                </Button>
              </div>
            </div>

            {cameraError && (
              <p className="mt-2 text-xs text-destructive" role="alert">
                {cameraError}
              </p>
            )}

            {cameraOpen && (
              <div className="mt-3 space-y-2">
                <video
                  ref={videoRef}
                  autoPlay
                  muted
                  playsInline
                  className="mx-auto max-h-72 w-full rounded-md bg-slate-950 object-contain"
                />
                <Button type="button" variant="outline" size="sm" onClick={stopCamera}>
                  {isPt ? "Cancelar câmera" : "Cancel camera"}
                </Button>
              </div>
            )}

            <div className="mt-4 grid gap-2 sm:grid-cols-[9rem_minmax(0,1fr)_auto] sm:items-end">
              <div className="space-y-1">
                <Label htmlFor="fiscal-state-select">{isPt ? "Estado" : "State"}</Label>
                <select
                  id="fiscal-state-select"
                  value={fiscalState}
                  onChange={(e) => setFiscalState(e.target.value === "parana" ? "parana" : "goias")}
                  className="h-10 w-full rounded-md border border-input bg-background px-3 text-sm"
                >
                  <option value="goias">Goiás (GO)</option>
                  <option value="parana">Paraná (PR)</option>
                </select>
              </div>
              <div className="space-y-1">
                <Label htmlFor="fiscal-source-input">NFC-e Access Key or QR URL</Label>
                <Input
                  id="fiscal-source-input"
                  placeholder={sourcePlaceholder}
                  value={sourceInput}
                  onChange={(e) => setSourceInput(e.target.value)}
                />
              </div>
              <Button
                type="button"
                variant="secondary"
                disabled={!sourceInput.trim() || parseSourceMutation.isPending}
                onClick={() => parseSourceMutation.mutate()}
              >
                {isPt ? "Consultar chave" : "Parse Source"}
              </Button>
            </div>
          </div>

          {parseResult?.duplicate_transaction && (
            <Badge variant="destructive">Duplicate Fiscal Link Detected</Badge>
          )}

          {parseResult?.lookup_required && !parsedDraft && (
            <div className="rounded-md border border-amber-400/50 bg-amber-50/70 p-3 text-xs text-amber-900 dark:bg-amber-950/30 dark:text-amber-200">
              <div className="flex items-center gap-2 font-medium">
                <AlertTriangle className="h-4 w-4 shrink-0" />
                <span>
                  {isPt
                    ? "Chave de acesso reconhecida! Para importar os itens automaticamente sem CAPTCHA, envie o arquivo XML ou uma foto/PDF do cupom."
                    : "Access key validated! To import line items without portal CAPTCHA, upload the XML file or a PDF/photo of the receipt."}
                </span>
              </div>
              {parseResult.resolved_access_key && (
                <p className="mt-1 font-mono text-[11px]">{parseResult.resolved_access_key}</p>
              )}
            </div>
          )}

          {parsedDraft && (
            <div className="space-y-4 rounded-md border border-border bg-card p-4">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="space-y-1">
                  <div className="flex flex-wrap items-center gap-2 font-semibold">
                    <span>{parsedDraft.issuer ?? "Parsed Receipt"}</span>
                    <Badge variant="secondary">{parsedDraft.source}</Badge>
                    {parseResult?.ocr_review && (
                      <Badge variant="outline">
                        OCR items: {parseResult.ocr_review.field_confidences.items}
                      </Badge>
                    )}
                  </div>
                  {parsedDraft.access_key && (
                    <p className="font-mono text-xs text-muted-foreground">{parsedDraft.access_key}</p>
                  )}
                  {parsedDraft.issued_at && (
                    <p className="text-xs text-muted-foreground">{parsedDraft.issued_at}</p>
                  )}
                </div>
                <div className="text-right font-mono text-sm">
                  <div className="font-bold text-foreground">
                    Total {formatCents(parsedDraft.total_cents)}
                  </div>
                  {parsedDraft.discount_cents > 0 && (
                    <div className="text-xs text-emerald-700 dark:text-emerald-300">
                      Discount {formatCents(parsedDraft.discount_cents)}
                    </div>
                  )}
                  {parsedDraft.freight_cents > 0 && (
                    <div className="text-xs text-muted-foreground">
                      Freight {formatCents(parsedDraft.freight_cents)}
                    </div>
                  )}
                  {parsedDraft.difference_cents !== 0 && (
                    <div className="text-xs text-amber-700 dark:text-amber-300">
                      Diff {formatCents(parsedDraft.difference_cents)}
                    </div>
                  )}
                </div>
              </div>

              <div className="overflow-x-auto rounded border border-border/70">
                <table className="w-full text-left text-xs">
                  <thead className="bg-muted/50 text-muted-foreground">
                    <tr>
                      <th className="px-3 py-1.5 font-medium">{isPt ? "Item" : "Description"}</th>
                      <th className="px-3 py-1.5 text-right font-medium">{isPt ? "Valor" : "Price"}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border/60">
                    {parsedDraft.items.map((item, idx) => (
                      <tr key={idx}>
                        <td className="px-3 py-1.5">
                          <span>{item.description}</span>{" "}
                          {item.confidence && <Badge variant="secondary">{item.confidence}</Badge>}
                        </td>
                        <td className="px-3 py-1.5 text-right font-mono">
                          {formatCents(item.price_cents)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <div className="flex flex-wrap gap-2">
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
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
            <div className="space-y-1">
              <Label htmlFor="draft-convert-cat">Conversion Leaf Category</Label>
              <select
                id="draft-convert-cat"
                className="h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
              <Label htmlFor="draft-convert-entity">{isPt ? "Entidade (opcional)" : "Entity (optional)"}</Label>
              <select
                id="draft-convert-entity"
                className="h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={convertEntityId}
                onChange={(e) => setConvertEntityId(e.target.value)}
              >
                <option value="">{isPt ? "Nenhuma" : "None"}</option>
                {entities.map((ent) => (
                  <option key={ent.id} value={ent.id}>
                    {ent.entity_name}
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="draft-convert-card">{isPt ? "Cartão (para conversão)" : "Card (for conversion)"}</Label>
              <select
                id="draft-convert-card"
                className="h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={activeCardId || ""}
                onChange={(e) => setConvertCardId(e.target.value)}
              >
                {userCards.length === 0 ? (
                  <option value="">{isPt ? "Nenhum cartão" : "No active cards"}</option>
                ) : (
                  userCards.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))
                )}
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
            <div className="space-y-1">
              <Label htmlFor="draft-convert-inst">{isPt ? "Parcelas" : "Installments"}</Label>
              <Input
                id="draft-convert-inst"
                type="number"
                min={1}
                max={120}
                value={convertInstallments}
                onChange={(e) => setConvertInstallments(e.target.value)}
              />
            </div>
          </div>

          <div className="grid gap-3 md:grid-cols-2">
            {(draftsQuery.data?.drafts ?? []).map((draft) => {
              const p = (draft.payload ?? {}) as Record<string, unknown>;
              const issuer = typeof p.issuer === "string" && p.issuer.trim() ? p.issuer : `Draft #${draft.id}`;
              const source = typeof p.source === "string" ? p.source : null;
              const issuedAt = typeof p.issued_at === "string" ? p.issued_at : null;
              const total = typeof p.total_cents === "number" ? p.total_cents : 0;
              const items = asDraftItems(p.items);
              const details = (p.fiscal_details && typeof p.fiscal_details === "object"
                ? (p.fiscal_details as Record<string, unknown>)
                : null);
              const reviewRequired = Boolean(details?.review_required);
              const isExpanded = Boolean(expandedDraftIds[draft.id]);

              return (
                <div
                  key={draft.id}
                  id={`fiscal_receipt_draft_${draft.id}`}
                  className="flex flex-col justify-between gap-3 rounded-lg border border-border bg-card p-3.5 shadow-xs transition hover:shadow-sm"
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5 font-semibold">
                        <FileText className="h-4 w-4 shrink-0 text-muted-foreground" />
                        <span className="truncate">{issuer}</span>
                        {source === "ocr" && <Badge variant="secondary">OCR</Badge>}
                        {draft.status === "processing" && (
                          <Badge variant="outline" className="border-amber-500/50 text-amber-700 dark:text-amber-300">
                            <span className="mr-1.5 inline-block size-2 animate-pulse rounded-full bg-amber-500" />
                            processing
                          </Badge>
                        )}
                        {draft.status === "failed" && <Badge variant="destructive">failed</Badge>}
                        {draft.status === "ready" && <Badge variant="default">ready</Badge>}
                      </div>
                      <p className="text-xs text-muted-foreground">
                        {[
                          issuedAt,
                          items.length > 0 ? `${items.length} ${items.length === 1 ? "item" : "items"}` : null,
                        ]
                          .filter(Boolean)
                          .join(" · ") || `Total ${formatCents(total)}`}
                      </p>
                      {reviewRequired && (
                        <p className="flex items-center gap-1 text-xs font-medium text-amber-700 dark:text-amber-300">
                          <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                          <span>{isPt ? "Revisão necessária (OCR)" : "Review required (OCR)"}</span>
                        </p>
                      )}
                      {draft.ocr_error && (
                        <p className="text-xs text-destructive">Error: {draft.ocr_error}</p>
                      )}
                    </div>
                    <Badge
                      variant="secondary"
                      className="shrink-0 bg-emerald-500/15 font-mono text-emerald-800 dark:text-emerald-300"
                    >
                      {formatCents(total)}
                    </Badge>
                  </div>

                  {items.length > 0 && (
                    <div className="rounded border border-border/60 bg-muted/20">
                      <button
                        type="button"
                        onClick={() =>
                          setExpandedDraftIds((prev) => ({ ...prev, [draft.id]: !prev[draft.id] }))
                        }
                        className="flex w-full cursor-pointer items-center justify-between px-2.5 py-1.5 text-xs font-medium text-muted-foreground hover:text-foreground"
                      >
                        <span>{isPt ? `Ver itens (${items.length})` : `Preview items (${items.length})`}</span>
                        {isExpanded ? <ChevronUp className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
                      </button>
                      {isExpanded && (
                        <div className="divide-y divide-border/50 border-t border-border/60 px-2.5 py-1 text-xs">
                          {items.map((item, idx) => (
                            <div key={idx} className="flex items-center justify-between py-1">
                              <span className="truncate pr-2">{item.description ?? `Item #${idx + 1}`}</span>
                              <span className="shrink-0 font-mono">
                                {formatCents(item.price_cents ?? 0)}
                              </span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}

                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    {draft.status === "processing" && (
                      <>
                        <Button size="sm" disabled>
                          <Wallet className="mr-1.5 h-3.5 w-3.5" />
                          Convert to Cash
                        </Button>
                        <Button variant="secondary" size="sm" disabled>
                          <CreditCard className="mr-1.5 h-3.5 w-3.5" />
                          Convert to Card
                        </Button>
                      </>
                    )}
                    {draft.status === "failed" && (
                      <Button variant="secondary" size="sm" onClick={() => retryOcrMutation.mutate(draft.id)}>
                        <RefreshCw className="mr-1.5 h-3.5 w-3.5" />
                        Retry OCR
                      </Button>
                    )}
                    {draft.status === "ready" && (
                      <>
                        {activeCategoryId > 0 && (
                          <Button size="sm" onClick={() => convertCashMutation.mutate(draft.id)}>
                            <Wallet className="mr-1.5 h-3.5 w-3.5" />
                            Convert to Cash
                          </Button>
                        )}
                        {activeCategoryId > 0 && activeCardId > 0 && (
                          <Button
                            variant="secondary"
                            size="sm"
                            onClick={() => convertCardMutation.mutate(draft.id)}
                          >
                            <CreditCard className="mr-1.5 h-3.5 w-3.5" />
                            Convert to Card
                          </Button>
                        )}
                      </>
                    )}
                    <Button
                      variant="outline"
                      size="sm"
                      className="ml-auto text-destructive hover:bg-destructive/10"
                      onClick={() => deleteDraftMutation.mutate(draft.id)}
                    >
                      <Trash2 className="mr-1.5 h-3.5 w-3.5" />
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
                className="h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
                className="flex flex-wrap items-center justify-between gap-2 rounded border border-border p-3 text-sm"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{att.filename}</span>
                  {att.content_type && <Badge variant="secondary">{att.content_type}</Badge>}
                  <span className="text-xs text-muted-foreground">{att.byte_size} bytes</span>
                </div>
                <div className="flex items-center gap-2">
                  <SafeLink
                    to={`/cash/${activeCashId}`}
                    className="inline-flex items-center gap-1 rounded border border-border px-2.5 py-1 text-xs hover:bg-accent"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>{isPt ? "Abrir" : "Open"}</span>
                  </SafeLink>
                  <Button variant="outline" size="sm" onClick={() => deleteAttachmentMutation.mutate(att.id)}>
                    {t.deleteItem}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
