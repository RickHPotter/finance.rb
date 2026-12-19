import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  RefreshCw,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import { useState } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { SafeLink } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  ApiClientError,
  fetchApiContract,
  fetchHealth,
  fetchHealthCheckDiagnostics,
  fetchReadiness,
  repairAllHealthChecksApi,
  repairHealthCheckApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { translateErrorKey } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";

interface CheckCopy {
  title: string;
  description: string;
}

function getCheckCopy(key: string, isPt: boolean): CheckCopy {
  const map: Record<string, { en: CheckCopy; pt: CheckCopy }> = {
    exchange_trio: {
      en: {
        title: "Exchange Trio Consistency",
        description:
          "Verifies entity_transactions exchange counts and return totals match actual exchange rows.",
      },
      pt: {
        title: "Consistência do Trio de Empréstimos",
        description:
          "Verifica se contagens e totais a retornar em entity_transactions batem com os registros de empréstimo.",
      },
    },
    exchange_return: {
      en: {
        title: "Exchange Return Categorization",
        description:
          "Ensures ExchangeReturn cash transactions keep their built-in EXCHANGE RETURN category.",
      },
      pt: {
        title: "Categorização de Retorno de Empréstimo",
        description:
          "Garante que transações ExchangeReturn possuam a categoria nativa EXCHANGE RETURN.",
      },
    },
    card_exchange_projection: {
      en: {
        title: "Card Exchange Projections",
        description:
          "Checks that card-bound exchanges have matching CardInstallment cash projection entries.",
      },
      pt: {
        title: "Projeções de Empréstimo no Cartão",
        description:
          "Verifica se empréstimos vinculados a cartão possuem projeção CardInstallment correspondente.",
      },
    },
    misplaced_exchange_intent: {
      en: {
        title: "Misplaced Exchange Intent",
        description:
          "Finds transactions with exchange records that are missing the built-in EXCHANGE category.",
      },
      pt: {
        title: "Intenção de Empréstimo sem Categoria",
        description:
          "Identifica transações com empréstimos que estão sem a categoria nativa EXCHANGE.",
      },
    },
    piggy_bank: {
      en: {
        title: "Piggy Bank Integrity",
        description:
          "Checks piggy_banks have valid return cash transactions and matching return_price totals.",
      },
      pt: {
        title: "Integridade dos Cofrinhos",
        description:
          "Verifica se cofrinhos possuem transação de retorno válida e return_price consistente.",
      },
    },
    allocation_rollups: {
      en: {
        title: "Category & Entity Rollup Totals",
        description:
          "Audits stored transaction counts and totals on Categories and Entities against live allocations.",
      },
      pt: {
        title: "Totais Agregados de Categorias e Entidades",
        description:
          "Audita contagens e totais armazenados em Categorias e Entidades contra alocações reais.",
      },
    },
  };
  const entry = map[key];
  if (!entry) {
    return { title: key, description: "" };
  }
  return isPt ? entry.pt : entry.en;
}

export function StatusPage() {
  const queryClient = useQueryClient();
  const { locale, me } = useAuth();
  const isPt = locale === "pt-BR";
  const { notifyError, notifySuccess } = useNotifications();

  const [expandedKeys, setExpandedKeys] = useState<Record<string, boolean>>({});
  const [confirmRepairTarget, setConfirmRepairTarget] = useState<string | "all" | null>(null);

  const healthQuery = useQuery({
    queryKey: ["health"],
    queryFn: fetchHealth,
  });

  const readinessQuery = useQuery({
    queryKey: ["readiness"],
    queryFn: fetchReadiness,
  });

  const contractQuery = useQuery({
    queryKey: ["api-contract"],
    queryFn: fetchApiContract,
  });

  const diagnosticsQuery = useQuery({
    queryKey: ["health-check-diagnostics"],
    queryFn: fetchHealthCheckDiagnostics,
    enabled: Boolean(me),
  });

  const repairOneMutation = useMutation({
    mutationFn: (checkKey: string) => repairHealthCheckApi(checkKey),
    onSuccess: async (res) => {
      setConfirmRepairTarget(null);
      notifySuccess(
        isPt
          ? `Reparo concluído: ${res.total_repaired} registro(s) corrigido(s).`
          : `Repair completed: ${res.total_repaired} record(s) fixed.`,
      );
      await queryClient.invalidateQueries({ queryKey: ["health-check-diagnostics"] });
      await queryClient.invalidateQueries({ queryKey: ["categories"] });
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : isPt
            ? "Falha ao executar reparo."
            : "Repair failed.";
      notifyError(msg);
    },
  });

  const repairAllMutation = useMutation({
    mutationFn: () => repairAllHealthChecksApi(),
    onSuccess: async (res) => {
      setConfirmRepairTarget(null);
      notifySuccess(
        isPt
          ? `Reparo geral concluído: ${res.total_repaired} registro(s) corrigido(s).`
          : `Repair all completed: ${res.total_repaired} record(s) fixed.`,
      );
      await queryClient.invalidateQueries({ queryKey: ["health-check-diagnostics"] });
      await queryClient.invalidateQueries({ queryKey: ["categories"] });
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : isPt
            ? "Falha ao executar reparo geral."
            : "Repair all failed.";
      notifyError(msg);
    },
  });

  const refreshAll = () => {
    void healthQuery.refetch();
    void readinessQuery.refetch();
    void contractQuery.refetch();
    if (me) {
      void diagnosticsQuery.refetch();
    }
  };

  const diag = diagnosticsQuery.data;
  const hasRepairableIssues =
    diag?.checks.some((c) => c.repairable && c.issues_count > 0) ?? false;

  return (
    <div className="flex w-full flex-col justify-center gap-6 py-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">
            {isPt ? "Saúde & Diagnósticos" : "Finance — Orochimaru Core"}
          </h1>
          <p className="text-sm text-muted-foreground">
            {isPt
              ? "Monitoramento da API, banco de dados e integridade financeira"
              : "Rust Axum + PostgreSQL API paired with React + Tauri"}
          </p>
        </div>
        <Button variant="outline" size="sm" onClick={refreshAll}>
          <RefreshCw className="mr-1.5 h-4 w-4" />
          {isPt ? "Atualizar" : "Refresh"}
        </Button>
      </div>

      <div className="grid gap-4 sm:grid-cols-2">
        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>API Liveness</CardTitle>
            <Badge variant={healthQuery.isError ? "destructive" : "default"}>
              {healthQuery.isLoading
                ? "Checking"
                : healthQuery.isError
                  ? "Offline"
                  : healthQuery.data?.status}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            {healthQuery.data ? (
              <dl className="space-y-1">
                <div>Service: {healthQuery.data.service}</div>
                <div>Environment: {healthQuery.data.env}</div>
                <div>Version: {healthQuery.data.version}</div>
              </dl>
            ) : (
              <span>Waiting for /api/v1/health response</span>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>PostgreSQL Readiness</CardTitle>
            <Badge variant={readinessQuery.isError ? "destructive" : "secondary"}>
              {readinessQuery.isLoading
                ? "Checking"
                : readinessQuery.isError
                  ? "Unavailable"
                  : readinessQuery.data?.status}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            {readinessQuery.data ? (
              <span>Database: {readinessQuery.data.database}</span>
            ) : (
              <span>Waiting for /api/v1/health/ready response</span>
            )}
          </CardContent>
        </Card>
      </div>

      {contractQuery.data?.features && (
        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>Runtime Contract</CardTitle>
            <Badge variant="secondary">
              {contractQuery.data.features.embedded_spa ? "Embedded SPA" : "External SPA"}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            <p>
              Models: {(contractQuery.data.supported_fiscal_models ?? []).join(", ")} | Locales:{" "}
              {(contractQuery.data.supported_locales ?? []).join(", ")} | Worker:{" "}
              {contractQuery.data.features.background_worker ? "Active" : "Disabled"}
            </p>
          </CardContent>
        </Card>
      )}

      {me && (
        <Card>
          <CardHeader className="flex flex-wrap flex-row items-center justify-between gap-3 space-y-0 pb-3">
            <div className="flex items-center gap-2.5">
              <ShieldCheck className="h-5 w-5 text-primary" />
              <div>
                <CardTitle>
                  {isPt ? "Diagnósticos de Integridade Financeira" : "Financial Integrity Diagnostics"}
                </CardTitle>
                {diag && (
                  <p className="mt-0.5 text-xs text-muted-foreground">
                    {isPt
                      ? `${diag.passing_checks}/${diag.total_checks} verificações OK · ${diag.total_findings} ocorrência(s)`
                      : `${diag.passing_checks}/${diag.total_checks} checks passing · ${diag.total_findings} finding(s)`}
                  </p>
                )}
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {diag && (
                <Badge variant={diag.total_findings === 0 ? "default" : "destructive"}>
                  {diag.total_findings === 0
                    ? isPt
                      ? "Saudável"
                      : "Healthy"
                    : isPt
                      ? `${diag.total_findings} problema(s)`
                      : `${diag.total_findings} issue(s)`}
                </Badge>
              )}
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={diagnosticsQuery.isFetching}
                onClick={() => void diagnosticsQuery.refetch()}
              >
                <RefreshCw
                  className={`mr-1.5 h-3.5 w-3.5 ${diagnosticsQuery.isFetching ? "animate-spin" : ""}`}
                />
                {isPt ? "Reexecutar" : "Re-run Diagnostics"}
              </Button>
              <Button
                type="button"
                size="sm"
                disabled={!hasRepairableIssues || repairAllMutation.isPending}
                onClick={() => setConfirmRepairTarget("all")}
              >
                <Wrench className="mr-1.5 h-3.5 w-3.5" />
                {isPt ? "Reparar Tudo" : "Repair All"}
              </Button>
            </div>
          </CardHeader>

          <CardContent className="space-y-3">
            {diagnosticsQuery.isLoading ? (
              <p className="py-4 text-sm text-muted-foreground">
                {isPt ? "Executando verificações de integridade..." : "Running integrity checks..."}
              </p>
            ) : !diag ? (
              <p className="py-4 text-sm text-muted-foreground">
                {isPt ? "Diagnósticos indisponíveis." : "Diagnostics unavailable."}
              </p>
            ) : (
              diag.checks.map((check) => {
                const copy = getCheckCopy(check.key, isPt);
                const isHealthy = check.issues_count === 0;
                const isExpanded = expandedKeys[check.key] ?? !isHealthy;
                return (
                  <div
                    key={check.key}
                    className="rounded-md border border-border bg-background/60 p-3"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <button
                        type="button"
                        className="flex min-w-0 flex-1 items-center gap-2 text-left"
                        onClick={() =>
                          setExpandedKeys((prev) => ({
                            ...prev,
                            [check.key]: !isExpanded,
                          }))
                        }
                      >
                        {isExpanded ? (
                          <ChevronDown className="h-4 w-4 shrink-0 text-muted-foreground" />
                        ) : (
                          <ChevronRight className="h-4 w-4 shrink-0 text-muted-foreground" />
                        )}
                        {isHealthy ? (
                          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-600" />
                        ) : (
                          <AlertTriangle className="h-4 w-4 shrink-0 text-amber-500" />
                        )}
                        <div className="min-w-0">
                          <div className="font-semibold text-sm text-foreground">
                            {copy.title}
                          </div>
                          {copy.description && (
                            <p className="text-xs text-muted-foreground">{copy.description}</p>
                          )}
                        </div>
                      </button>

                      <div className="flex items-center gap-2">
                        <Badge variant={isHealthy ? "secondary" : "destructive"}>
                          {isHealthy
                            ? "OK"
                            : isPt
                              ? `${check.issues_count} achado(s)`
                              : `${check.issues_count} finding(s)`}
                        </Badge>
                        {check.repairable && !isHealthy && (
                          <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={repairOneMutation.isPending}
                            onClick={() => setConfirmRepairTarget(check.key)}
                          >
                            <Wrench className="mr-1 h-3.5 w-3.5" />
                            {isPt ? "Reparar" : "Repair"}
                          </Button>
                        )}
                      </div>
                    </div>

                    {isExpanded && check.findings.length > 0 && (
                      <div className="mt-3 space-y-1.5 border-t border-border/60 pt-2.5">
                        {check.findings.map((finding, idx) => (
                          <div
                            key={`${finding.record_type}-${finding.record_id}-${idx}`}
                            className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-border/60 bg-muted/25 px-2.5 py-1.5 text-xs"
                          >
                            <div className="min-w-0 space-y-0.5">
                              <div className="flex items-center gap-2">
                                <span className="rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-[10px] font-semibold">
                                  {finding.record_type} #{finding.record_id}
                                </span>
                                <span className="font-semibold text-foreground">
                                  {finding.label}
                                </span>
                              </div>
                              <p className="font-mono text-[11px] text-muted-foreground">
                                {finding.detail}
                              </p>
                            </div>
                            {finding.link_path && (
                              <SafeLink
                                to={finding.link_path}
                                className="inline-flex items-center gap-1 font-semibold text-primary hover:underline"
                              >
                                <span>{isPt ? "Abrir" : "Open"}</span>
                                <ExternalLink className="h-3 w-3" />
                              </SafeLink>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </CardContent>
        </Card>
      )}

      <ModalDialog
        open={confirmRepairTarget !== null}
        title={
          confirmRepairTarget === "all"
            ? isPt
              ? "Confirmar Reparo Geral"
              : "Confirm Repair All"
            : isPt
              ? "Confirmar Reparo"
              : "Confirm Repair"
        }
        onClose={() => setConfirmRepairTarget(null)}
        maxWidthClass="max-w-md"
      >
        <p className="text-sm text-muted-foreground">
          {confirmRepairTarget === "all"
            ? isPt
              ? "Isso executará todos os reparos automáticos disponíveis para as inconsistências encontradas. Deseja continuar?"
              : "This will apply all available automatic repairs for the detected integrity findings. Continue?"
            : isPt
              ? `Executar reparo automático para "${getCheckCopy(confirmRepairTarget ?? "", isPt).title}"?`
              : `Run automatic repair for "${getCheckCopy(confirmRepairTarget ?? "", isPt).title}"?`}
        </p>
        <div className="mt-4 flex justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            onClick={() => setConfirmRepairTarget(null)}
          >
            {isPt ? "Cancelar" : "Cancel"}
          </Button>
          <Button
            type="button"
            disabled={repairOneMutation.isPending || repairAllMutation.isPending}
            onClick={() => {
              if (confirmRepairTarget === "all") {
                repairAllMutation.mutate();
              } else if (confirmRepairTarget) {
                repairOneMutation.mutate(confirmRepairTarget);
              }
            }}
          >
            {isPt ? "Confirmar" : "Confirm"}
          </Button>
        </div>
      </ModalDialog>
    </div>
  );
}
