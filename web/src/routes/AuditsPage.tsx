import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowLeft,
  ExternalLink,
  Eye,
  History,
  RefreshCw,
  RotateCcw,
  Search,
} from "lucide-react";
import { useMemo, useState } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { SafeLink } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  executeRollbackApi,
  getAuditOperation,
  listAuditOperations,
  previewRollbackApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";
import type { AuditOperationDto } from "@/types/generated/AuditOperationDto";
import type { RollbackPreviewDto } from "@/types/generated/RollbackPreviewDto";

function extractActionLabel(op: AuditOperationDto): string {
  if (op.metadata && typeof op.metadata === "object" && "action" in op.metadata) {
    const raw = (op.metadata as Record<string, unknown>).action;
    if (typeof raw === "string" && raw.trim()) {
      return raw.replace(/_/g, " ");
    }
  }
  return op.source;
}

function linkForAuditItem(itemType: string, itemId: number): string | null {
  switch (itemType) {
    case "CardTransaction":
      return `/card-transactions/${itemId}/edit`;
    case "CashTransaction":
      return `/cash/${itemId}/edit`;
    case "Budget":
      return `/budgets/${itemId}/edit`;
    case "Investment":
      return `/piggy-banks/${itemId}/edit`;
    case "Subscription":
      return `/subscriptions/${itemId}/edit`;
    case "Category":
      return `/categories/${itemId}`;
    case "Entity":
      return `/entities/${itemId}`;
    case "UserCard":
      return `/cards/${itemId}/edit`;
    case "UserBankAccount":
      return `/accounts/${itemId}/edit`;
    case "HealthCheck":
      return "/status";
    case "Context":
      return "/contexts";
    case "Friendship":
      return "/friends";
    default:
      return null;
  }
}

function formatDiffValue(val: unknown): string {
  if (val === null || val === undefined) return "null";
  if (typeof val === "string") return val;
  if (typeof val === "number" || typeof val === "boolean") return String(val);
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}

export function AuditsPage() {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const queryClient = useQueryClient();
  const { notifyError, notifySuccess } = useNotifications();

  const [selectedOpId, setSelectedOpId] = useState<string>("");
  const [preview, setPreview] = useState<RollbackPreviewDto | null>(null);
  const [confirmExecuteOpen, setConfirmExecuteOpen] = useState(false);
  const [statusNote, setStatusNote] = useState<string | null>(null);
  const [searchTerm, setSearchTerm] = useState("");
  const [sourceFilter, setSourceFilter] = useState("all");
  const [resultFilter, setResultFilter] = useState("all");

  const opsQuery = useQuery({
    queryKey: ["audit-operations"],
    queryFn: () => listAuditOperations(100),
  });

  const detailQuery = useQuery({
    queryKey: ["audit-operation", selectedOpId],
    queryFn: () => getAuditOperation(selectedOpId),
    enabled: Boolean(selectedOpId),
  });

  const previewMutation = useMutation({
    mutationFn: (opId: string) => previewRollbackApi(opId),
    onSuccess: (data) => {
      setPreview(data);
      setStatusNote(null);
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : t.errors.generic;
      setStatusNote(msg);
      notifyError(msg);
    },
  });

  const executeMutation = useMutation({
    mutationFn: () => {
      if (!preview) throw new Error("no preview");
      return executeRollbackApi(preview.operation_id, {
        preview_digest: preview.preview_digest,
      });
    },
    onSuccess: (res) => {
      setConfirmExecuteOpen(false);
      const msg = `Rollback ${res.status} (${res.rollback_operation_id ?? "none"})`;
      setStatusNote(msg);
      notifySuccess(msg);
      void queryClient.invalidateQueries({ queryKey: ["audit-operations"] });
      if (selectedOpId) {
        void queryClient.invalidateQueries({ queryKey: ["audit-operation", selectedOpId] });
      }
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : t.errors.generic;
      setStatusNote(msg);
      notifyError(msg);
    },
  });

  const filteredOperations = useMemo(() => {
    const ops = opsQuery.data?.operations ?? [];
    const q = searchTerm.trim().toLowerCase();
    return ops.filter((op) => {
      if (sourceFilter !== "all" && op.source !== sourceFilter) return false;
      if (resultFilter !== "all" && op.result !== resultFilter) return false;
      if (!q) return true;
      const action = extractActionLabel(op).toLowerCase();
      return (
        op.id.toLowerCase().includes(q) ||
        op.source.toLowerCase().includes(q) ||
        action.includes(q)
      );
    });
  }, [opsQuery.data?.operations, resultFilter, searchTerm, sourceFilter]);

  const activeOp =
    detailQuery.data?.operation ??
    opsQuery.data?.operations?.find((o) => o.id === selectedOpId) ??
    null;

  // --- Standalone full-page Inspect / Rollback Preview view ---
  if (selectedOpId) {
    return (
      <div className="space-y-6">
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-border bg-card px-4 py-3">
          <div className="flex min-w-0 items-center gap-3">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => {
                setSelectedOpId("");
                setPreview(null);
                setStatusNote(null);
              }}
            >
              <ArrowLeft className="mr-1.5 h-4 w-4" />
              {isPt ? "Voltar" : "Back to Audit Operations"}
            </Button>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h1 className="truncate text-lg font-bold capitalize">
                  {activeOp ? extractActionLabel(activeOp) : selectedOpId}
                </h1>
                {activeOp && (
                  <>
                    <Badge variant="outline">{activeOp.source}</Badge>
                    <Badge
                      variant={activeOp.result === "committed" ? "default" : "destructive"}
                    >
                      {activeOp.result}
                    </Badge>
                    {activeOp.rollback_of_operation_id && (
                      <Badge variant="secondary">rollback</Badge>
                    )}
                  </>
                )}
              </div>
              <p className="truncate font-mono text-xs text-muted-foreground">
                {selectedOpId}
                {activeOp ? ` · ${activeOp.created_at}` : ""}
              </p>
            </div>
          </div>

          <Button
            type="button"
            variant="secondary"
            size="sm"
            disabled={previewMutation.isPending}
            onClick={() => previewMutation.mutate(selectedOpId)}
          >
            <RotateCcw className="mr-1.5 h-3.5 w-3.5" />
            {t.previewRollback}
          </Button>
        </div>

        {statusNote && (
          <p className="text-sm text-muted-foreground" role="status">
            {statusNote}
          </p>
        )}

        {previewMutation.isPending && (
          <Card>
            <CardContent className="py-6 text-sm text-muted-foreground">
              {isPt ? "Calculando prévia de rollback..." : "Computing rollback preview..."}
            </CardContent>
          </Card>
        )}

        {preview && (
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <AlertTriangle className="h-4 w-4 text-amber-500" />
                <span>{isPt ? "Prévia de Rollback" : "Rollback Preview"}</span>
                <Badge variant={preview.state === "previewable" ? "default" : "destructive"}>
                  {preview.state}
                </Badge>
              </CardTitle>
            </CardHeader>
            <CardContent className="space-y-3 text-xs">
              {preview.global_issues.length > 0 && (
                <p className="text-destructive">Issues: {preview.global_issues.join(", ")}</p>
              )}
              {preview.rows.map((row) => (
                <div key={row.key} className="rounded border border-border p-2.5">
                  <div>
                    <strong>{row.key}</strong> — action: {row.action}
                  </div>
                  {row.conflicts.length > 0 && (
                    <div className="text-destructive">Conflicts: {row.conflicts.join(", ")}</div>
                  )}
                  {row.prohibitions.length > 0 && (
                    <div className="text-destructive">
                      Prohibitions: {row.prohibitions.join(", ")}
                    </div>
                  )}
                </div>
              ))}
              {preview.state === "previewable" && (
                <Button
                  type="button"
                  variant="destructive"
                  disabled={executeMutation.isPending}
                  onClick={() => setConfirmExecuteOpen(true)}
                >
                  {t.confirmRollback}
                </Button>
              )}
            </CardContent>
          </Card>
        )}

        <Card>
          <CardHeader>
            <CardTitle className="flex flex-wrap items-center justify-between gap-2">
              <span>
                {isPt ? "Versões & Alterações" : "Versions & Diff Viewer"} (
                {(detailQuery.data?.versions ?? []).length})
              </span>
            </CardTitle>
          </CardHeader>
          <CardContent className="space-y-3 text-xs">
            {detailQuery.isLoading ? (
              <p className="py-6 text-center text-sm text-muted-foreground">
                {isPt ? "Carregando versões..." : "Loading versions..."}
              </p>
            ) : (detailQuery.data?.versions ?? []).length === 0 ? (
              <p className="py-6 text-center text-sm text-muted-foreground">
                {isPt
                  ? "Nenhuma versão registrada para esta operação."
                  : "No versions recorded for this operation."}
              </p>
            ) : (
              (detailQuery.data?.versions ?? []).map((v) => {
                const link = linkForAuditItem(v.item_type, v.item_id);
                const changes =
                  v.object_changes &&
                  typeof v.object_changes === "object" &&
                  !Array.isArray(v.object_changes)
                    ? Object.entries(v.object_changes as Record<string, unknown>)
                    : [];
                const eventVariant =
                  v.event === "create"
                    ? "default"
                    : v.event === "destroy"
                      ? "destructive"
                      : "secondary";

                return (
                  <div key={v.id} className="space-y-2 rounded-md border border-border p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <Badge variant={eventVariant}>{v.event}</Badge>
                        <span className="font-mono font-semibold">
                          {v.item_type}#{v.item_id}
                        </span>
                        <Badge variant="outline">{v.mutation_source}</Badge>
                        <span className="font-mono text-muted-foreground">{v.created_at}</span>
                      </div>
                      {link && v.event !== "destroy" && (
                        <SafeLink
                          to={link}
                          className="inline-flex items-center gap-1 font-semibold text-primary hover:underline"
                        >
                          <span>{isPt ? "Abrir registro" : "Open record"}</span>
                          <ExternalLink className="h-3 w-3" />
                        </SafeLink>
                      )}
                    </div>

                    {changes.length > 0 && (
                      <div className="overflow-x-auto rounded-sm border border-border/70">
                        <table className="w-full text-left text-[11px]">
                          <thead className="border-b border-border/70 bg-muted/40">
                            <tr>
                              <th className="px-2 py-1 font-semibold">
                                {isPt ? "Campo" : "Field"}
                              </th>
                              <th className="px-2 py-1 font-semibold">
                                {isPt ? "Antes" : "Before"}
                              </th>
                              <th className="px-2 py-1 font-semibold">
                                {isPt ? "Depois" : "After"}
                              </th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-border/50 font-mono">
                            {changes.map(([field, rawPair]) => {
                              const pair = Array.isArray(rawPair) ? rawPair : [null, rawPair];
                              return (
                                <tr key={field}>
                                  <td className="px-2 py-1 font-semibold text-foreground">
                                    {field}
                                  </td>
                                  <td className="px-2 py-1 text-rose-700 line-through dark:text-rose-300">
                                    {formatDiffValue(pair[0])}
                                  </td>
                                  <td className="px-2 py-1 text-emerald-700 dark:text-emerald-300">
                                    {formatDiffValue(pair[1])}
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>
                        </table>
                      </div>
                    )}

                    {v.object !== null && (
                      <details className="rounded-sm border border-border/50 bg-muted/20 px-2.5 py-1.5">
                        <summary className="cursor-pointer font-medium text-muted-foreground">
                          {isPt ? "Snapshot do registro" : "Record snapshot"}
                        </summary>
                        <pre className="mt-1.5 overflow-x-auto font-mono text-[11px] text-foreground">
                          {JSON.stringify(v.object, null, 2)}
                        </pre>
                      </details>
                    )}
                  </div>
                );
              })
            )}
          </CardContent>
        </Card>

        <ModalDialog
          open={confirmExecuteOpen && preview !== null}
          title={isPt ? "Confirmar Rollback" : "Confirm Rollback"}
          onClose={() => setConfirmExecuteOpen(false)}
          maxWidthClass="max-w-md"
        >
          <p className="text-sm text-muted-foreground">
            {isPt
              ? "Esta ação reverterá as alterações desta operação no banco de dados. Deseja continuar?"
              : "This will revert the recorded changes for this operation in the database. Continue?"}
          </p>
          <div className="mt-4 flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setConfirmExecuteOpen(false)}
            >
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button
              type="button"
              variant="destructive"
              disabled={executeMutation.isPending}
              onClick={() => executeMutation.mutate()}
            >
              {t.confirmRollback}
            </Button>
          </div>
        </ModalDialog>
      </div>
    );
  }

  // --- #index view ---
  return (
    <div className="space-y-6">
      <Card>
        <CardHeader className="flex flex-wrap flex-row items-center justify-between gap-3 space-y-0">
          <div className="flex items-center gap-2">
            <History className="h-5 w-5 text-primary" />
            <CardTitle>{t.auditsTitle}</CardTitle>
          </div>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={opsQuery.isFetching}
            onClick={() => void opsQuery.refetch()}
          >
            <RefreshCw
              className={`mr-1.5 h-3.5 w-3.5 ${opsQuery.isFetching ? "animate-spin" : ""}`}
            />
            {isPt ? "Atualizar" : "Refresh"}
          </Button>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-2 sm:grid-cols-12">
            <div className="relative sm:col-span-6">
              <Search className="pointer-events-none absolute top-3 left-2.5 h-4 w-4 text-muted-foreground" />
              <Input
                placeholder={
                  isPt ? "Filtrar por ação, origem ou ID..." : "Filter by action, source, or ID..."
                }
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                className="pl-8"
              />
            </div>
            <div className="sm:col-span-3">
              <Select
                ariaLabel={isPt ? "Origem" : "Source"}
                searchable={false}
                value={sourceFilter}
                onValueChange={setSourceFilter}
                options={[
                  { value: "all", label: isPt ? "Todas origens" : "All sources" },
                  { value: "api", label: "api" },
                  { value: "rollback", label: "rollback" },
                  { value: "actionable_message", label: "actionable_message" },
                ]}
              />
            </div>
            <div className="sm:col-span-3">
              <Select
                ariaLabel={isPt ? "Resultado" : "Result"}
                searchable={false}
                value={resultFilter}
                onValueChange={setResultFilter}
                options={[
                  { value: "all", label: isPt ? "Todos resultados" : "All results" },
                  { value: "committed", label: "committed" },
                  { value: "rolled_back", label: "rolled_back" },
                ]}
              />
            </div>
          </div>

          {statusNote && (
            <p className="text-sm text-muted-foreground" role="status">
              {statusNote}
            </p>
          )}

          {filteredOperations.length === 0 ? (
            <p className="py-6 text-center text-sm text-muted-foreground">
              {isPt ? "Nenhuma operação encontrada." : "No audit operations found."}
            </p>
          ) : (
            <div className="space-y-2.5">
              {filteredOperations.map((op) => {
                const actionLabel = extractActionLabel(op);
                return (
                  <div
                    key={op.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-background/60 p-3"
                  >
                    <div className="space-y-1">
                      <div className="flex flex-wrap items-center gap-2 text-sm font-medium">
                        <span className="font-semibold capitalize">{actionLabel}</span>
                        <Badge variant="outline">{op.source}</Badge>
                        <Badge variant={op.result === "committed" ? "default" : "destructive"}>
                          {op.result}
                        </Badge>
                        {op.rollback_of_operation_id && (
                          <Badge variant="secondary">rollback</Badge>
                        )}
                      </div>
                      <p className="font-mono text-xs text-muted-foreground">
                        {op.id} · {op.created_at}
                      </p>
                    </div>
                    <div className="flex gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => {
                          setSelectedOpId(op.id);
                          setPreview(null);
                        }}
                      >
                        <Eye className="mr-1 h-3.5 w-3.5" />
                        {isPt ? "Inspecionar" : "Inspect"}
                      </Button>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => {
                          setSelectedOpId(op.id);
                          setPreview(null);
                          previewMutation.mutate(op.id);
                        }}
                      >
                        <RotateCcw className="mr-1 h-3.5 w-3.5" />
                        {t.previewRollback}
                      </Button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
