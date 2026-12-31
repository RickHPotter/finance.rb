import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Copy, ExternalLink, Link2, RefreshCw, Trash2 } from "lucide-react";
import {
  createEntityLedgerShare,
  listEntityLedgerShares,
  revokeEntityLedgerShare,
  rotateEntityLedgerShare,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { useNotifications } from "@/lib/notifications";

export function EntityLedgerSharesCard({
  entityId,
  entityPublicId,
}: {
  entityId: number;
  entityPublicId?: string;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const queryClient = useQueryClient();
  const { notifySuccess, notifyError } = useNotifications();
  const [latestSharePath, setLatestSharePath] = useState<string | null>(null);

  const sharesQuery = useQuery({
    queryKey: ["entity-ledger-shares", entityId],
    queryFn: () => listEntityLedgerShares(entityId),
  });

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ["entity-ledger-shares", entityId] });
  };

  const createMutation = useMutation({
    mutationFn: () => createEntityLedgerShare(entityId),
    onSuccess: (res) => {
      setLatestSharePath(res.share_path);
      invalidate();
      notifySuccess(isPt ? "Link de compartilhamento criado." : "Share link created.");
    },
    onError: () => {
      notifyError(isPt ? "Falha ao criar link." : "Failed to create share link.");
    },
  });

  const rotateMutation = useMutation({
    mutationFn: (publicId: string) => rotateEntityLedgerShare(entityId, publicId),
    onSuccess: (res) => {
      setLatestSharePath(res.share_path);
      invalidate();
      notifySuccess(isPt ? "Link rotacionado com sucesso." : "Share link rotated.");
    },
    onError: () => {
      notifyError(isPt ? "Falha ao rotacionar link." : "Failed to rotate share link.");
    },
  });

  const revokeMutation = useMutation({
    mutationFn: (publicId: string) => revokeEntityLedgerShare(entityId, publicId),
    onSuccess: () => {
      invalidate();
      notifySuccess(isPt ? "Link revogado." : "Share link revoked.");
    },
    onError: () => {
      notifyError(isPt ? "Falha ao revogar link." : "Failed to revoke share link.");
    },
  });

  const fullUrl = (path: string) =>
    typeof window !== "undefined" ? `${window.location.origin}${path}` : path;

  const copyUrl = async (path: string) => {
    try {
      await navigator.clipboard.writeText(fullUrl(path));
      notifySuccess(isPt ? "Link copiado!" : "Link copied!");
    } catch {
      notifyError(isPt ? "Não foi possível copiar." : "Could not copy link.");
    }
  };

  const shares = sharesQuery.data?.shares ?? [];

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={createMutation.isPending}
          onClick={() => createMutation.mutate()}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground hover:opacity-90 disabled:opacity-50"
        >
          <Link2 className="h-3.5 w-3.5" aria-hidden="true" />
          {isPt ? "Gerar link público" : "Create share link"}
        </button>

        {entityPublicId ? (
          <a
            href={`/internal/${entityPublicId}`}
            target="_blank"
            rel="noreferrer"
            className="inline-flex h-8 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground hover:bg-accent"
          >
            <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
            {isPt ? "Abrir livro interno" : "Open internal book"}
          </a>
        ) : null}
      </div>

      {latestSharePath ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs">
          <div className="min-w-0">
            <div className="font-semibold text-emerald-800 dark:text-emerald-200">
              {isPt ? "Novo link (exibido apenas uma vez):" : "New share link (shown once):"}
            </div>
            <div className="truncate font-mono text-foreground">{fullUrl(latestSharePath)}</div>
          </div>
          <button
            type="button"
            onClick={() => void copyUrl(latestSharePath)}
            className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-md border border-border bg-background px-2.5 text-xs font-medium hover:bg-accent"
          >
            <Copy className="h-3 w-3" aria-hidden="true" />
            {isPt ? "Copiar" : "Copy"}
          </button>
        </div>
      ) : null}

      {shares.length === 0 ? (
        <p className="text-xs text-muted-foreground">
          {isPt ? "Nenhum link criado ainda." : "No share links created yet."}
        </p>
      ) : (
        <div className="divide-y divide-border rounded-lg border border-border">
          {shares.map((share) => (
            <div
              key={share.public_id}
              className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs"
            >
              <div className="min-w-0 space-y-0.5">
                <div className="flex items-center gap-2">
                  <span className="font-mono text-foreground">
                    {share.public_id.slice(0, 8)}...
                  </span>
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase ${
                      share.state === "active"
                        ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                        : "bg-muted text-muted-foreground"
                    }`}
                  >
                    {share.state}
                  </span>
                </div>
                <div className="text-[11px] text-muted-foreground">
                  {isPt ? "Acessos" : "Views"}: {share.access_count}
                </div>
              </div>

              {share.state === "active" ? (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={rotateMutation.isPending}
                    onClick={() => rotateMutation.mutate(share.public_id)}
                    className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-md border border-border bg-background px-2 text-xs hover:bg-accent"
                  >
                    <RefreshCw className="h-3 w-3" aria-hidden="true" />
                    {isPt ? "Rotacionar" : "Rotate"}
                  </button>
                  <button
                    type="button"
                    disabled={revokeMutation.isPending}
                    onClick={() => revokeMutation.mutate(share.public_id)}
                    className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-md border border-red-500/40 bg-red-500/10 px-2 text-xs text-red-700 hover:bg-red-500 hover:text-white dark:text-red-300"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                    {isPt ? "Revogar" : "Revoke"}
                  </button>
                </div>
              ) : null}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
