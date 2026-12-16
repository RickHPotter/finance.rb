import { useMutation } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  applyAllocationMutationApi,
  previewAllocationMutationApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";
import type { AllocationMutationPreviewDto } from "@/types/generated/AllocationMutationPreviewDto";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { EntityDto } from "@/types/generated/EntityDto";

type ActionKey =
  | "category_add"
  | "category_remove"
  | "category_switch"
  | "entity_add"
  | "entity_remove"
  | "entity_switch";

const ACTION_DEFS: Array<{
  key: ActionKey;
  allocationType: "category" | "entity";
  operation: "add" | "remove" | "switch";
  en: string;
  pt: string;
}> = [
  {
    key: "category_add",
    allocationType: "category",
    operation: "add",
    en: "Add category",
    pt: "Adicionar categoria",
  },
  {
    key: "category_remove",
    allocationType: "category",
    operation: "remove",
    en: "Remove category",
    pt: "Remover categoria",
  },
  {
    key: "category_switch",
    allocationType: "category",
    operation: "switch",
    en: "Switch category",
    pt: "Trocar categoria",
  },
  {
    key: "entity_add",
    allocationType: "entity",
    operation: "add",
    en: "Add entity",
    pt: "Adicionar entidade",
  },
  {
    key: "entity_remove",
    allocationType: "entity",
    operation: "remove",
    en: "Remove entity",
    pt: "Remover entidade",
  },
  {
    key: "entity_switch",
    allocationType: "entity",
    operation: "switch",
    en: "Switch entity",
    pt: "Trocar entidade",
  },
];

const REASON_LABELS: Record<string, { en: string; pt: string }> = {
  ready: { en: "Ready to apply", pt: "Pronto para aplicar" },
  destination_present: {
    en: "Destination is already assigned",
    pt: "O destino já está atribuído",
  },
  source_absent: { en: "Source is not assigned", pt: "A origem não está atribuída" },
  same_category: {
    en: "Source and destination categories are the same",
    pt: "As categorias de origem e destino são iguais",
  },
  same_entity: {
    en: "Source and destination entities are the same",
    pt: "As entidades de origem e destino são iguais",
  },
  same_target: {
    en: "Source and destination are the same",
    pt: "Origem e destino são iguais",
  },
  category_not_owned: {
    en: "Category does not belong to your account",
    pt: "A categoria não pertence à sua conta",
  },
  category_inactive: { en: "Category is inactive", pt: "A categoria está inativa" },
  category_protected: {
    en: "Built-in category must use its domain workflow",
    pt: "A categoria interna deve usar seu fluxo de domínio",
  },
  subscription_owned_category: {
    en: "Category is managed by a Subscription",
    pt: "A categoria é gerenciada por uma Assinatura",
  },
  entity_not_owned: {
    en: "Entity does not belong to your account",
    pt: "A entidade não pertence à sua conta",
  },
  entity_inactive: { en: "Entity is inactive", pt: "A entidade está inativa" },
  entity_protected: {
    en: "Self and friend identities must use the form workflow",
    pt: "Identidades próprias e de amigos devem usar o formulário",
  },
  entity_allocation_not_neutral: {
    en: "Entity has a payer, value, return, or exchange role",
    pt: "A entidade possui papel de pagador, valor, retorno ou câmbio",
  },
  structural_entity_allocation: {
    en: "Entity belongs to an inseparable structural workflow",
    pt: "A entidade pertence a um fluxo estrutural inseparável",
  },
  subscription_owned_entity: {
    en: "Entity is managed by a Subscription",
    pt: "A entidade é gerenciada por uma Assinatura",
  },
  composite_transaction: {
    en: "Composite transactions must be edited via line items",
    pt: "Transações compostas devem ser editadas pelos itens",
  },
  invalid_final_state: {
    en: "The resulting Budget would be invalid",
    pt: "O Orçamento resultante seria inválido",
  },
};

export function AllocationMutationModal({
  open,
  ownerType,
  ownerIds,
  selectedRowCount,
  categories,
  entities,
  onClose,
  onApplied,
}: {
  open: boolean;
  ownerType: "CardTransaction" | "CashTransaction" | "Budget";
  ownerIds: number[];
  selectedRowCount: number;
  categories: CategoryDto[];
  entities: EntityDto[];
  onClose: () => void;
  onApplied: () => Promise<void> | void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const { notifyError, notifySuccess } = useNotifications();

  const [actionKey, setActionKey] = useState<ActionKey>("category_add");
  const [sourceId, setSourceId] = useState("");
  const [destinationId, setDestinationId] = useState("");
  const [preview, setPreview] = useState<AllocationMutationPreviewDto | null>(null);
  const [confirmed, setConfirmed] = useState(false);

  const activeDef = ACTION_DEFS.find((d) => d.key === actionKey) ?? ACTION_DEFS[0];

  useEffect(() => {
    if (open) {
      setPreview(null);
      setConfirmed(false);
    }
  }, [open]);

  const targetOptions = useMemo<SelectOption[]>(() => {
    if (activeDef.allocationType === "category") {
      return categories
        .filter((c) => c.active && !c.built_in)
        .map((c) => ({
          value: String(c.id),
          label: translateCategoryName(c.category_name, c.built_in, locale),
          swatchColour: c.colour,
          swatchTextColour: c.resolved_text_colour,
        }));
    }
    return entities
      .filter((e) => e.active && (activeDef.operation === "switch" || !e.built_in))
      .map((e) => ({
        value: String(e.id),
        label: e.entity_name,
        avatarName: e.avatar_name,
      }));
  }, [activeDef, categories, entities, locale]);

  const needsSource = activeDef.operation !== "add";
  const needsDest = activeDef.operation !== "remove";
  const canPreview =
    ownerIds.length > 0 &&
    (!needsSource || Boolean(sourceId)) &&
    (!needsDest || Boolean(destinationId));

  const previewMutation = useMutation({
    mutationFn: () =>
      previewAllocationMutationApi({
        owner_type: ownerType,
        owner_ids: ownerIds,
        selected_row_count: selectedRowCount,
        allocation_type: activeDef.allocationType,
        operation: activeDef.operation,
        source_id: needsSource && sourceId ? Number(sourceId) : null,
        destination_id: needsDest && destinationId ? Number(destinationId) : null,
      }),
    onSuccess: (res) => {
      setPreview(res);
      setConfirmed(false);
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : isPt
            ? "Erro ao gerar prévia."
            : "Failed to preview allocation changes.";
      notifyError(msg);
    },
  });

  const applyMutation = useMutation({
    mutationFn: (mode: "strict" | "eligible_only") =>
      applyAllocationMutationApi({
        owner_type: ownerType,
        owner_ids: ownerIds,
        selected_row_count: selectedRowCount,
        allocation_type: activeDef.allocationType,
        operation: activeDef.operation,
        source_id: needsSource && sourceId ? Number(sourceId) : null,
        destination_id: needsDest && destinationId ? Number(destinationId) : null,
        mode,
        digest: preview?.digest ?? "",
        confirmed,
      }),
    onSuccess: async () => {
      notifySuccess(
        isPt
          ? "As alterações de alocação foram aplicadas."
          : "Allocation changes were applied.",
      );
      setPreview(null);
      setConfirmed(false);
      await onApplied();
      onClose();
    },
    onError: (err) => {
      const msg =
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : isPt
            ? "Erro ao aplicar alterações."
            : "Failed to apply allocation changes.";
      notifyError(msg);
    },
  });

  return (
    <ModalDialog
      open={open}
      title={isPt ? "Editar alocações" : "Edit allocations"}
      onClose={onClose}
    >
      <div className="space-y-4 text-sm">
        <p className="text-xs text-muted-foreground">
          {isPt
            ? "Escolha uma ação de alocação, revise os registros afetados e aplique somente a prévia validada."
            : "Choose an allocation action, review affected records, and apply only the validated server preview."}
        </p>

        {!preview ? (
          <>
            <div className="space-y-1.5">
              <Label>{isPt ? "Ação" : "Action"}</Label>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                {ACTION_DEFS.map((def) => {
                  const selected = def.key === actionKey;
                  return (
                    <Button
                      key={def.key}
                      type="button"
                      size="sm"
                      variant={selected ? "default" : "outline"}
                      aria-pressed={selected}
                      onClick={() => {
                        setActionKey(def.key);
                        setSourceId("");
                        setDestinationId("");
                        setPreview(null);
                      }}
                    >
                      {isPt ? def.pt : def.en}
                    </Button>
                  );
                })}
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              {needsSource && (
                <div className="space-y-1">
                  <Label>{isPt ? "Origem" : "Source"}</Label>
                  <Select
                    ariaLabel={isPt ? "Origem" : "Source"}
                    placeholder={
                      activeDef.allocationType === "category"
                        ? isPt
                          ? "Escolha uma categoria"
                          : "Choose a category"
                        : isPt
                          ? "Escolha uma entidade"
                          : "Choose an entity"
                    }
                    value={sourceId}
                    onValueChange={setSourceId}
                    portal
                    options={targetOptions}
                  />
                </div>
              )}

              {needsDest && (
                <div className="space-y-1">
                  <Label>{isPt ? "Destino" : "Destination"}</Label>
                  <Select
                    ariaLabel={isPt ? "Destino" : "Destination"}
                    placeholder={
                      activeDef.allocationType === "category"
                        ? isPt
                          ? "Escolha uma categoria"
                          : "Choose a category"
                        : isPt
                          ? "Escolha uma entidade"
                          : "Choose an entity"
                    }
                    value={destinationId}
                    onValueChange={setDestinationId}
                    portal
                    options={targetOptions}
                  />
                </div>
              )}
            </div>

            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="outline" onClick={onClose}>
                {isPt ? "Cancelar" : "Cancel"}
              </Button>
              <Button
                type="button"
                disabled={!canPreview || previewMutation.isPending}
                onClick={() => previewMutation.mutate()}
              >
                {isPt ? "Pré-visualizar alterações" : "Preview changes"}
              </Button>
            </div>
          </>
        ) : (
          <div className="space-y-3">
            <div className="flex flex-wrap items-center gap-2 text-xs">
              <Badge variant="outline">
                {isPt ? "Registros únicos" : "Unique records"}: {preview.unique_owner_count}
              </Badge>
              <Badge variant="secondary">
                {isPt ? "Afetados" : "Affected"}: {preview.affected_count}
              </Badge>
              <Badge variant="outline">
                {isPt ? "Sem alteração" : "No change"}: {preview.noop_count}
              </Badge>
              <Badge variant={preview.conflict_count > 0 ? "destructive" : "outline"}>
                {isPt ? "Conflitos" : "Conflicts"}: {preview.conflict_count}
              </Badge>
            </div>

            <div className="max-h-56 space-y-2 overflow-y-auto rounded-md border border-border p-2.5 text-xs">
              {preview.reasons.map((grp) => {
                const label =
                  REASON_LABELS[grp.reason_code]?.[isPt ? "pt" : "en"] ?? grp.reason_code;
                return (
                  <div
                    key={`${grp.status}-${grp.reason_code}`}
                    className="flex flex-col gap-1 rounded border border-border/70 bg-muted/20 px-2.5 py-2"
                  >
                    <div className="flex items-center justify-between gap-2 font-semibold">
                      <span>{label}</span>
                      <Badge variant={grp.status === "conflict" ? "destructive" : "outline"}>
                        {grp.count}
                      </Badge>
                    </div>
                    {grp.owners.length > 0 && (
                      <div className="truncate text-[11px] text-muted-foreground">
                        {grp.owners.map((o) => o.description).join(", ")}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            <label className="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                checked={confirmed}
                onChange={(e) => setConfirmed(e.target.checked)}
                className="h-4 w-4 rounded border-border"
              />
              <span>
                {isPt
                  ? "Confirmo as alterações de alocação acima."
                  : "I confirm the allocation changes above."}
              </span>
            </label>

            <div className="flex flex-wrap justify-between gap-2 pt-2">
              <Button type="button" variant="outline" onClick={() => setPreview(null)}>
                {isPt ? "Alterar ação" : "Change action"}
              </Button>
              <div className="flex flex-wrap gap-2">
                {preview.eligible_only_available && (
                  <Button
                    type="button"
                    variant="secondary"
                    disabled={!confirmed || applyMutation.isPending}
                    onClick={() => applyMutation.mutate("eligible_only")}
                  >
                    {isPt ? "Aplicar somente elegíveis" : "Apply eligible only"}
                  </Button>
                )}
                <Button
                  type="button"
                  disabled={
                    !confirmed || !preview.strict_apply_available || applyMutation.isPending
                  }
                  onClick={() => applyMutation.mutate("strict")}
                >
                  {isPt ? "Aplicar tudo" : "Apply all"}
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
