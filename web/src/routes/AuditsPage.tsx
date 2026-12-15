import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  ApiClientError,
  executeRollbackApi,
  getAuditOperation,
  listAuditOperations,
  previewRollbackApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import type { RollbackPreviewDto } from "@/types/generated/RollbackPreviewDto";

export function AuditsPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();

  const [selectedOpId, setSelectedOpId] = useState<string>("");
  const [preview, setPreview] = useState<RollbackPreviewDto | null>(null);
  const [statusNote, setStatusNote] = useState<string | null>(null);

  const opsQuery = useQuery({
    queryKey: ["audit-operations"],
    queryFn: () => listAuditOperations(50),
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
      setStatusNote(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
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
      setStatusNote(`Rollback ${res.status} (${res.rollback_operation_id ?? "none"})`);
      void queryClient.invalidateQueries({ queryKey: ["audit-operations"] });
    },
    onError: (err) => {
      setStatusNote(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
    },
  });

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t.auditsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          {statusNote && (
            <p className="text-sm text-muted-foreground" role="status">
              {statusNote}
            </p>
          )}
          {(opsQuery.data?.operations ?? []).map((op) => (
            <div
              key={op.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
            >
              <div className="space-y-1">
                <div className="flex items-center gap-2 text-sm font-medium">
                  <span>{op.source}</span>
                  <Badge variant={op.result === "committed" ? "default" : "destructive"}>
                    {op.result}
                  </Badge>
                  {op.rollback_of_operation_id && <Badge variant="secondary">rollback</Badge>}
                </div>
                <p className="font-mono text-xs text-muted-foreground">{op.id}</p>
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
                  Inspect
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    setSelectedOpId(op.id);
                    previewMutation.mutate(op.id);
                  }}
                >
                  {t.previewRollback}
                </Button>
              </div>
            </div>
          ))}
        </CardContent>
      </Card>

      {detailQuery.data && (
        <Card>
          <CardHeader>
            <CardTitle>Versions ({detailQuery.data.versions.length})</CardTitle>
          </CardHeader>
          <CardContent className="space-y-2 text-xs">
            {detailQuery.data.versions.map((v) => (
              <div key={v.id} className="rounded border border-border p-2">
                {v.item_type}#{v.item_id} — <strong>{v.event}</strong> ({v.mutation_source})
              </div>
            ))}
          </CardContent>
        </Card>
      )}

      {preview && (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <span>Rollback Preview</span>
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
              <div key={row.key} className="rounded border border-border p-2">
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
              <Button onClick={() => executeMutation.mutate()}>{t.confirmRollback}</Button>
            )}
          </CardContent>
        </Card>
      )}
    </div>
  );
}
