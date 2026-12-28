import { Download, Paperclip, Trash2, Upload } from "lucide-react";
import { useState, type ChangeEvent } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { Button } from "@/components/ui/button";
import { fetchAttachmentBlob } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { useNotifications } from "@/lib/notifications";
import type { AttachmentDto } from "@/types/generated/AttachmentDto";

const MAX_FILES = 5;
const MAX_BYTES = 10 * 1024 * 1024;

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function TransactionAttachmentsModal({
  existingAttachments,
  pendingFiles,
  onChangePendingFiles,
  onDeleteExistingAttachment,
  deletingId,
  showLabel = false,
  buttonClassName,
  buttonId,
}: {
  existingAttachments: AttachmentDto[];
  pendingFiles: File[];
  onChangePendingFiles: (next: File[]) => void;
  onDeleteExistingAttachment?: (id: number) => void;
  deletingId?: number | null;
  showLabel?: boolean;
  buttonClassName?: string;
  buttonId?: string;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const { notifyError } = useNotifications();
  const [open, setOpen] = useState(false);

  const totalCount = existingAttachments.length + pendingFiles.length;

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const incoming = Array.from(e.target.files ?? []);
    e.target.value = "";
    if (incoming.length === 0) return;

    const accepted: File[] = [];
    for (const file of incoming) {
      if (existingAttachments.length + pendingFiles.length + accepted.length >= MAX_FILES) {
        notifyError(
          isPt ? `Máximo de ${MAX_FILES} anexos permitido.` : `Maximum of ${MAX_FILES} attachments allowed.`,
        );
        break;
      }
      if (file.size > MAX_BYTES) {
        notifyError(
          isPt
            ? `"${file.name}" excede o limite de 10 MB.`
            : `"${file.name}" exceeds the 10 MB limit.`,
        );
        continue;
      }
      accepted.push(file);
    }

    if (accepted.length > 0) {
      onChangePendingFiles([...pendingFiles, ...accepted]);
    }
  };

  const handleDownload = async (att: AttachmentDto) => {
    try {
      const blob = await fetchAttachmentBlob(att.id);
      const url = URL.createObjectURL(blob);
      window.open(url, "_blank", "noopener,noreferrer");
      window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
    } catch {
      notifyError(isPt ? "Não foi possível abrir o anexo." : "Failed to open attachment.");
    }
  };

  return (
    <>
      <Button
        id={buttonId}
        type="button"
        variant="outline"
        onClick={() => setOpen(true)}
        aria-label={isPt ? `Anexos (${totalCount})` : `Attachments (${totalCount})`}
        title={isPt ? `Anexos (${totalCount})` : `Attachments (${totalCount})`}
        className={buttonClassName ?? "w-full justify-center gap-2 px-3"}
      >
        <Paperclip className="h-4 w-4 shrink-0 text-muted-foreground" />
        {showLabel && <span>{isPt ? "Anexos" : "Attachments"}</span>}
        <span
          className={`inline-flex h-5 min-w-5 items-center justify-center rounded-full px-1.5 font-mono text-[11px] font-semibold ${
            totalCount > 0
              ? "bg-sky-500/15 text-sky-700 dark:text-sky-300"
              : "bg-muted text-muted-foreground"
          }`}
        >
          {totalCount}
        </span>
      </Button>

      <ModalDialog
        open={open}
        title={isPt ? "Comprovantes e anexos" : "Receipts & attachments"}
        onClose={() => setOpen(false)}
      >
        <div className="space-y-4">
          <label className="flex cursor-pointer flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border bg-muted/20 px-4 py-5 text-center transition-colors hover:border-sky-500/60 hover:bg-muted/35">
            <Upload className="h-5 w-5 text-muted-foreground" />
            <span className="text-sm font-medium text-foreground">
              {isPt ? "Selecionar arquivos para anexar" : "Choose files to attach"}
            </span>
            <span className="text-xs text-muted-foreground">
              {isPt
                ? `Até ${MAX_FILES} arquivos · máx. 10 MB cada`
                : `Up to ${MAX_FILES} files · max 10 MB each`}
            </span>
            <input
              type="file"
              multiple
              onChange={handleFileChange}
              className="sr-only"
              disabled={totalCount >= MAX_FILES}
            />
          </label>

          {existingAttachments.length > 0 && (
            <div className="space-y-2">
              <p className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                {isPt ? "Anexos salvos" : "Saved attachments"}
              </p>
              <ul className="divide-y divide-border rounded-lg border border-border">
                {existingAttachments.map((att) => (
                  <li
                    key={att.id}
                    className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-medium text-foreground">{att.filename}</p>
                      <p className="text-[11px] text-muted-foreground">
                        {formatBytes(att.byte_size)}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => handleDownload(att)}
                        aria-label={`Open ${att.filename}`}
                      >
                        <Download className="h-3.5 w-3.5" />
                      </Button>
                      {onDeleteExistingAttachment && (
                        <Button
                          type="button"
                          variant="destructive"
                          size="sm"
                          disabled={deletingId === att.id}
                          onClick={() => onDeleteExistingAttachment(att.id)}
                          aria-label={`Remove ${att.filename}`}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {pendingFiles.length > 0 && (
            <div className="space-y-2">
              <p className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                {isPt ? "Prontos para envio" : "Queued for upload"}
              </p>
              <ul className="divide-y divide-border rounded-lg border border-border">
                {pendingFiles.map((file, idx) => (
                  <li
                    key={`${file.name}-${file.size}-${idx}`}
                    className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-medium text-foreground">{file.name}</p>
                      <p className="text-[11px] text-muted-foreground">
                        {formatBytes(file.size)}
                      </p>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() =>
                        onChangePendingFiles(pendingFiles.filter((_, i) => i !== idx))
                      }
                      aria-label={`Remove queued ${file.name}`}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </li>
                ))}
              </ul>
            </div>
          )}

          <div className="flex justify-end">
            <Button type="button" variant="outline" onClick={() => setOpen(false)}>
              {isPt ? "Concluir" : "Done"}
            </Button>
          </div>
        </div>
      </ModalDialog>
    </>
  );
}
