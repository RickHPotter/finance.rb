import { Eye, FolderPlus, GitMerge, Pencil, Trash2 } from "lucide-react";
import type { ReactNode } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { IndexActionLink, SafeLink } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

export type ResourceStatusFilter = "all" | "active" | "inactive";

export function StatusBadge({ active }: { active: boolean }) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  return (
    <Badge
      variant={active ? "secondary" : "outline"}
      className={
        active
          ? "border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
          : "text-muted-foreground"
      }
    >
      {active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
    </Badge>
  );
}

export function DataIndexShell({
  title,
  newTo,
  newLabel,
  searchTerm,
  onSearchChange,
  searchPlaceholder,
  statusFilter,
  onStatusFilterChange,
  extraFilters,
  extraHeaderActions,
  errorText,
  empty,
  emptyLabel,
  headers,
  children,
}: {
  title: string;
  newTo: string;
  newLabel: string;
  searchTerm: string;
  onSearchChange: (next: string) => void;
  searchPlaceholder: string;
  statusFilter: ResourceStatusFilter;
  onStatusFilterChange: (next: ResourceStatusFilter) => void;
  extraFilters?: ReactNode;
  extraHeaderActions?: ReactNode;
  errorText?: string | null;
  empty: boolean;
  emptyLabel?: string;
  headers: Array<{ key: string; label: string; align?: "left" | "center" | "right" }>;
  children: ReactNode;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";

  return (
    <div className="w-full space-y-4">
      {errorText && (
        <div
          role="alert"
          className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-sm text-destructive"
        >
          {errorText}
        </div>
      )}

      {/* Row 1: Prominent page header + far-right New button */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border pb-3">
        <h1 className="text-2xl font-bold tracking-tight text-foreground">{title}</h1>
        <div className="flex flex-wrap items-center gap-2">
          {extraHeaderActions}
          <IndexActionLink to={newTo} label={newLabel} />
        </div>
      </div>

      {/* Row 2: Domain filter toolbar */}
      <div className="flex flex-wrap items-center gap-3 rounded-lg border border-border bg-muted/30 p-3">
        <Input
          aria-label={searchPlaceholder}
          className="max-w-xs bg-background"
          placeholder={searchPlaceholder}
          value={searchTerm}
          onChange={(e) => onSearchChange(e.target.value)}
        />
        <select
          aria-label={isPt ? "Status" : "Status"}
          className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
          value={statusFilter}
          onChange={(e) => onStatusFilterChange(e.target.value as ResourceStatusFilter)}
        >
          <option value="all">{isPt ? "Todos" : "All"}</option>
          <option value="active">{isPt ? "Ativos" : "Active"}</option>
          <option value="inactive">{isPt ? "Inativos" : "Inactive"}</option>
        </select>
        {extraFilters}
      </div>

      {/* Row 3: Clean DataTable */}
      <div className="overflow-x-auto rounded-lg border border-border bg-card shadow-xs">
        <table className="w-full border-collapse text-sm">
          <thead>
            <tr className="border-b border-border bg-muted/40 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {headers.map((h) => (
                <th
                  key={h.key}
                  className={`px-3 py-2.5 ${
                    h.align === "right"
                      ? "text-right"
                      : h.align === "center"
                        ? "text-center"
                        : "text-left"
                  }`}
                >
                  {h.label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-border/70">
            {empty ? (
              <tr>
                <td
                  colSpan={headers.length}
                  className="px-4 py-8 text-center text-sm text-muted-foreground"
                >
                  {emptyLabel ?? (isPt ? "Nenhum registro encontrado." : "No records found.")}
                </td>
              </tr>
            ) : (
              children
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}

const ICON_BTN_BASE =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

export function TableRowActions({
  showTo,
  editTo,
  addSubcategoryTo,
  onMerge,
  onDelete,
  itemLabel,
}: {
  showTo: string;
  editTo?: string;
  addSubcategoryTo?: string;
  onMerge?: () => void;
  onDelete?: () => void;
  itemLabel: string;
}) {
  return (
    <div className="flex items-center justify-end gap-1">
      <SafeLink
        to={showTo}
        className={ICON_BTN_BASE}
        aria-label={`Show ${itemLabel}`}
        title={`Show ${itemLabel}`}
      >
        <Eye className="h-3.5 w-3.5" />
      </SafeLink>
      {editTo && (
        <SafeLink
          to={editTo}
          className={ICON_BTN_BASE}
          aria-label={`Edit ${itemLabel}`}
          title={`Edit ${itemLabel}`}
        >
          <Pencil className="h-3.5 w-3.5" />
        </SafeLink>
      )}
      {addSubcategoryTo && (
        <SafeLink
          to={addSubcategoryTo}
          className={ICON_BTN_BASE}
          aria-label={`Add subcategory to ${itemLabel}`}
          title={`Add subcategory to ${itemLabel}`}
        >
          <FolderPlus className="h-3.5 w-3.5" />
        </SafeLink>
      )}
      {onMerge && (
        <button
          type="button"
          className={ICON_BTN_BASE}
          aria-label={`Merge ${itemLabel}`}
          title={`Merge ${itemLabel}`}
          onClick={onMerge}
        >
          <GitMerge className="h-3.5 w-3.5" />
        </button>
      )}
      {onDelete && (
        <button
          type="button"
          className={`${ICON_BTN_BASE} text-destructive hover:bg-destructive/10 hover:text-destructive`}
          aria-label={`Delete ${itemLabel}`}
          title={`Delete ${itemLabel}`}
          onClick={onDelete}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      )}
    </div>
  );
}

export function ConfirmDeleteDialog({
  open,
  targetName,
  pending,
  onConfirm,
  onClose,
}: {
  open: boolean;
  targetName: string | null;
  pending: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const isPt = locale === "pt-BR";

  return (
    <ModalDialog
      open={open}
      title={isPt ? "Confirmar exclusão" : "Confirm deletion"}
      onClose={onClose}
    >
      <div className="space-y-4 text-sm">
        <p className="text-muted-foreground">
          {isPt ? "Deseja realmente excluir" : "Are you sure you want to delete"}{" "}
          <strong className="text-foreground">{targetName}</strong>?
        </p>
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={onClose}>
            {t.closeLabel}
          </Button>
          <Button type="button" variant="destructive" disabled={pending} onClick={onConfirm}>
            {t.deleteItem}
          </Button>
        </div>
      </div>
    </ModalDialog>
  );
}
