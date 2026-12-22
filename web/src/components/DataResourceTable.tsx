import { Eye, FolderPlus, GitMerge, Pencil, Trash2 } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { IndexActionLink, SafeLink } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { useIsMobile } from "@/lib/use-is-mobile";

export type ResourceStatusFilter = "all" | "active" | "inactive";

export function StatusBadge({ active }: { active: boolean }) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable) {
        return;
      }
      if (e.key.toLowerCase() === "f") {
        e.preventDefault();
        const input = document.getElementById("data-index-search") as HTMLInputElement | null;
        if (input) {
          input.focus();
          input.select();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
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
  empty,
  emptyLabel,
  headers,
  mobileCards,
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
  mobileCards?: ReactNode;
  children: ReactNode;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const isMobile = useIsMobile();

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable) {
        return;
      }
      if (e.key.toLowerCase() === "f") {
        e.preventDefault();
        const input = document.getElementById("data-index-search") as HTMLInputElement | null;
        if (input) {
          input.focus();
          input.select();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <div className="w-full space-y-4">
      {/* Row 1: Prominent page header + far-right New button */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 border-b border-border pb-3 sm:gap-3">
        <h1 className="text-xl font-bold tracking-tight text-foreground sm:text-2xl">{title}</h1>
        <div className="flex flex-wrap items-center gap-2">
          {extraHeaderActions}
          <IndexActionLink to={newTo} label={newLabel} />
        </div>
      </div>

      {/* Row 2: Domain filter toolbar */}
      <div className="flex flex-col gap-2.5 rounded-lg border border-border bg-muted/30 p-2.5 sm:flex-row sm:flex-wrap sm:items-center sm:gap-3 sm:p-3">
        <Input
          id="data-index-search"
          aria-label={searchPlaceholder}
          className="w-full bg-background sm:max-w-xs"
          placeholder={searchPlaceholder}
          value={searchTerm}
          onChange={(e) => onSearchChange(e.target.value)}
        />
        <Select
          ariaLabel="Status"
          className="w-full sm:w-36"
          searchable={false}
          value={statusFilter}
          onValueChange={(val) => onStatusFilterChange(val as ResourceStatusFilter)}
          options={[
            { value: "all", label: isPt ? "Todos" : "All" },
            { value: "active", label: isPt ? "Ativos" : "Active" },
            { value: "inactive", label: isPt ? "Inativos" : "Inactive" },
          ]}
        />
        {extraFilters}
      </div>

      {/* Row 3: Mobile stacked cards or Desktop DataTable */}
      {isMobile && mobileCards ? (
        empty ? (
          <div className="rounded-lg border border-border bg-card px-4 py-8 text-center text-sm text-muted-foreground shadow-xs">
            {emptyLabel ?? (isPt ? "Nenhum registro encontrado." : "No records found.")}
          </div>
        ) : (
          <div className="space-y-2.5">{mobileCards}</div>
        )
      ) : (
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
      )}
    </div>
  );
}

const ICON_BTN_BASE =
  "inline-flex h-9 w-9 items-center justify-center rounded-md border border-border bg-background text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground sm:h-7 sm:w-7";

export function TableRowActions({
  showTo,
  editTo,
  referencesTo,
  addSubcategoryTo,
  onMerge,
  onDelete,
  itemLabel,
}: {
  showTo: string;
  editTo?: string;
  referencesTo?: string;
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
      {referencesTo && (
        <SafeLink
          to={referencesTo}
          className={ICON_BTN_BASE}
          aria-label={`Edit references for ${itemLabel}`}
          title={`Edit references for ${itemLabel}`}
        >
          <GitMerge className="h-3.5 w-3.5" />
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
          <Button
            type="button"
            variant="destructive"
            data-autofocus=""
            disabled={pending}
            onClick={onConfirm}
          >
            {t.deleteItem}
          </Button>
        </div>
      </div>
    </ModalDialog>
  );
}
