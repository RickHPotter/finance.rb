import { Plus, Settings2, Trash2, Users, X } from "lucide-react";
import { useState } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { EntityAvatar } from "@/components/EntityAvatar";
import { ModalDialog } from "@/components/ModalDialog";
import {
  EntityExchangeModal,
  type DraftEntityExchange,
  type DraftExchangeRow,
  type EntityExchangeGroup,
} from "@/components/transaction-form/EntityExchangeModal";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, type SelectOption } from "@/components/ui/select";
import { useAuth } from "@/lib/auth-context";
import { formatCents, todayIsoDate } from "@/lib/money";
import { cn } from "@/lib/utils";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { LineItemKind } from "@/types/generated/LineItemKind";

export type { DraftEntityExchange, DraftExchangeRow };

export interface DraftLineItem {
  key: string;
  description: string;
  item_kind: LineItemKind;
  price: number;
  category_id: string;
  entity_id: string;
  exchange?: DraftEntityExchange;
}

export function TransactionAllocationsAndSplit({
  splitMode,
  onSplitModeChange,
  splitSupported = true,
  parentPriceCents,
  selectedCategoryIds,
  onRemoveCategory,
  selectedEntityIds,
  onRemoveEntity,
  categories,
  entities,
  categoryOptions,
  entityOptions,
  draftLineItems,
  onChangeDraftLineItems,
  draftExchanges,
  onChangeDraftExchanges,
  defaultDate,
  firstBillingDate,
  cardDueDateDay,
  isCardTransaction = true,
  isNonCreditCard = false,
  parentInstallmentsCount = 1,
  readOnlyAllocations = false,
  onEnsureExchangeCategory,
}: {
  splitMode: boolean;
  onSplitModeChange: (next: boolean) => void;
  splitSupported?: boolean;
  parentPriceCents: number;
  selectedCategoryIds: string[];
  onRemoveCategory: (id: string) => void;
  selectedEntityIds: string[];
  onRemoveEntity: (id: string) => void;
  categories: CategoryDto[];
  entities: EntityDto[];
  categoryOptions: SelectOption[];
  entityOptions: SelectOption[];
  draftLineItems: DraftLineItem[];
  onChangeDraftLineItems: (next: DraftLineItem[]) => void;
  draftExchanges: Record<number, DraftEntityExchange>;
  onChangeDraftExchanges: (next: Record<number, DraftEntityExchange>) => void;
  defaultDate?: string;
  firstBillingDate?: string;
  cardDueDateDay?: number | null;
  isCardTransaction?: boolean;
  isNonCreditCard?: boolean;
  parentInstallmentsCount?: number;
  readOnlyAllocations?: boolean;
  onEnsureExchangeCategory?: () => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";

  const [defaultsOpen, setDefaultsOpen] = useState(false);
  const [bulkCatId, setBulkCatId] = useState("");
  const [bulkEntId, setBulkEntId] = useState("");

  const [exchangeModalState, setExchangeModalState] = useState<{
    mode: "single" | "split";
    entityId: number;
    focusedGroupKey?: string;
  } | null>(null);

  const categoryById = new Map(categories.map((c) => [String(c.id), c]));
  const entityById = new Map(entities.map((e) => [String(e.id), e]));
  const exchangeCategory = categories.find(
    (c) => c.built_in && c.category_name.toUpperCase() === "EXCHANGE",
  );

  const allocatedSum = draftLineItems.reduce((sum, item) => sum + item.price, 0);
  const difference = parentPriceCents - allocatedSum;
  const isBalanced = draftLineItems.length >= 2 && difference === 0;

  const openSingleEntityModal = (entityId: number) => {
    setExchangeModalState({ mode: "single", entityId });
  };

  const openSplitEntityModal = (item: DraftLineItem) => {
    const entId = Number(item.entity_id);
    if (!Number.isFinite(entId) || entId <= 0) return;
    setExchangeModalState({
      mode: "split",
      entityId: entId,
      focusedGroupKey: item.key,
    });
  };

  const addLineItem = (kind: LineItemKind) => {
    const nextIdx = draftLineItems.length;
    const nextItem: DraftLineItem = {
      key: `li-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      description: kind === "discount" ? (isPt ? "Desconto" : "Discount") : "",
      item_kind: kind,
      price: kind === "discount" ? 0 : difference,
      category_id: bulkCatId,
      entity_id: bulkEntId,
    };
    onChangeDraftLineItems([...draftLineItems, nextItem]);
    if (typeof window !== "undefined") {
      window.requestAnimationFrame(() => {
        const targetId = kind === "discount" ? `li-price-${nextIdx}` : `li-desc-${nextIdx}`;
        document.getElementById(targetId)?.focus();
      });
    }
  };

  const applyBulkDefaults = () => {
    onChangeDraftLineItems(
      draftLineItems.map((item) => ({
        ...item,
        category_id: bulkCatId || item.category_id,
        entity_id: bulkEntId || item.entity_id,
      })),
    );
    setDefaultsOpen(false);
  };

  const activeExchangeEntity =
    exchangeModalState !== null
      ? entityById.get(String(exchangeModalState.entityId))
      : undefined;

  const modalGroups: EntityExchangeGroup[] = (() => {
    if (!exchangeModalState) return [];
    if (exchangeModalState.mode === "single") {
      const existing = draftExchanges[exchangeModalState.entityId];
      return [
        {
          key: "parent",
          targetTotalCents: parentPriceCents,
          initial: existing ?? {
            entity_id: exchangeModalState.entityId,
            price: parentPriceCents,
            price_to_be_returned: 0,
            exchanges: [],
          },
        },
      ];
    }

    return draftLineItems
      .filter(
        (item) =>
          item.item_kind !== "discount" &&
          Number(item.entity_id) === exchangeModalState.entityId,
      )
      .map((item, idx) => ({
        key: item.key,
        title: item.description.trim() || `${isPt ? "Item" : "Item"} ${idx + 1}`,
        targetTotalCents: item.price,
        initial: item.exchange ?? {
          entity_id: exchangeModalState.entityId,
          price: item.price,
          price_to_be_returned: 0,
          exchanges: [],
        },
      }));
  })();

  return (
    <div className="space-y-2.5">
      <div className="flex border-b border-border">
        <button
          type="button"
          onClick={() => onSplitModeChange(false)}
          className={cn(
            "cursor-pointer border-b-2 px-4 py-2 text-sm font-medium transition-colors",
            !splitMode
              ? "border-sky-500 text-foreground"
              : "border-transparent text-muted-foreground hover:text-foreground",
          )}
        >
          <span id="single-purchase-tab">{isPt ? "Compra única" : "Single Purchase"}</span>
        </button>
        <button
          type="button"
          disabled={!splitSupported}
          onClick={() => {
            onSplitModeChange(true);
            if (draftLineItems.length === 0) {
              onChangeDraftLineItems([
                {
                  key: "li-1",
                  description: "",
                  item_kind: "product",
                  price: parentPriceCents,
                  category_id: selectedCategoryIds[0] ?? "",
                  entity_id: selectedEntityIds[0] ?? "",
                },
                {
                  key: "li-2",
                  description: "",
                  item_kind: "product",
                  price: 0,
                  category_id: selectedCategoryIds[0] ?? "",
                  entity_id: selectedEntityIds[0] ?? "",
                },
              ]);
            }
          }}
          className={cn(
            "cursor-pointer border-b-2 px-4 py-2 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-45",
            splitMode
              ? "border-sky-500 text-foreground"
              : "border-transparent text-muted-foreground hover:text-foreground",
          )}
        >
          <span id="split-purchase-tab">{isPt ? "Compra dividida" : "Split Purchase"}</span>
        </button>
      </div>

      {!splitMode ? (
        <div className="rounded-lg border border-border bg-card">
          <div className="grid grid-cols-2 rounded-t-lg border-b border-border bg-muted/40 px-3 py-1.5 text-xs font-medium text-muted-foreground">
            <div>{isPt ? "Categorias" : "Categories"}</div>
            <div className="border-l border-border pl-3">{isPt ? "Entidades" : "Entities"}</div>
          </div>
          <div className="grid grid-cols-1 divide-y divide-border md:grid-cols-2 md:divide-x md:divide-y-0">
            <div
              id="single-categories-stack"
              tabIndex={-1}
              className="flex min-h-14 flex-wrap items-center gap-2 p-3 focus:outline-none focus:ring-2 focus:ring-inset focus:ring-sky-500/40"
            >
              {selectedCategoryIds.length === 0 ? (
                <span className="text-xs text-muted-foreground">
                  {isPt ? "Nenhuma categoria selecionada." : "No categories selected."}
                </span>
              ) : (
                selectedCategoryIds.map((id) => {
                  const cat = categoryById.get(id);
                  if (!cat) return null;
                  return (
                    <span
                      key={id}
                      className="inline-flex h-8 items-center gap-1.5 rounded-full px-2.5 text-xs font-semibold leading-none shadow-xs"
                      style={{
                        backgroundColor: cat.colour,
                        color: cat.resolved_text_colour,
                      }}
                    >
                      <span>{cat.category_name}</span>
                      {!readOnlyAllocations && (
                        <button
                          type="button"
                          aria-label={`Remove ${cat.category_name}`}
                          onClick={() => onRemoveCategory(id)}
                          className="cursor-pointer rounded-full p-0.5 hover:bg-black/15"
                        >
                          <X className="h-3 w-3" />
                        </button>
                      )}
                    </span>
                  );
                })
              )}
            </div>

            <div
              id="single-entities-stack"
              tabIndex={-1}
              className="flex min-h-14 flex-wrap items-center gap-2 p-3 focus:outline-none focus:ring-2 focus:ring-inset focus:ring-sky-500/40"
            >
              {selectedEntityIds.length === 0 ? (
                <span className="text-xs text-muted-foreground">
                  {isPt ? "Nenhuma entidade selecionada." : "No entities selected."}
                </span>
              ) : (
                selectedEntityIds.map((id) => {
                  const ent = entityById.get(id);
                  if (!ent) return null;
                  const exCfg = draftExchanges[ent.id];
                  const exCount = exCfg?.exchanges.length ?? 0;
                  return readOnlyAllocations ? (
                    <div
                      key={id}
                      className="inline-flex h-8 items-center gap-2 rounded-sm border border-border bg-muted/30 px-2 text-xs font-medium leading-none text-foreground"
                    >
                      <EntityAvatar
                        name={ent.entity_name}
                        avatarName={ent.avatar_name}
                        avatarAttachmentId={ent.avatar_attachment_id}
                        sizeClass="size-5"
                        iconClass="h-3 w-3"
                        alt=""
                      />
                      <span>{ent.entity_name}</span>
                    </div>
                  ) : (
                    <div
                      key={id}
                      className="inline-flex h-8 items-center gap-1 rounded-lg border border-border bg-muted/30 pr-1 text-xs font-medium leading-none text-foreground"
                    >
                      <button
                        type="button"
                        onClick={() => openSingleEntityModal(ent.id)}
                        className="inline-flex h-full cursor-pointer items-center gap-2 px-2 hover:text-sky-600 dark:hover:text-sky-300"
                      >
                        <EntityAvatar
                          name={ent.entity_name}
                          avatarName={ent.avatar_name}
                          avatarAttachmentId={ent.avatar_attachment_id}
                          sizeClass="size-5"
                          iconClass="h-3 w-3"
                          alt=""
                        />
                        <span>{ent.entity_name}</span>
                        {exCount > 0 && (
                          <span className="rounded bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-sky-700 dark:text-sky-300">
                            {exCount}
                          </span>
                        )}
                      </button>
                      <button
                        type="button"
                        aria-label={`Remove ${ent.entity_name}`}
                        onClick={() => onRemoveEntity(id)}
                        className="cursor-pointer rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </div>
                  );
                })
              )}
            </div>
          </div>
        </div>
      ) : (
        <div className="overflow-hidden rounded-lg border border-border bg-card">
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border bg-muted/40 px-3 py-2 text-xs">
            <div className="flex items-center gap-1.5">
              <span className="text-muted-foreground">
                {isPt ? "Total pai:" : "Parent Total:"}
              </span>
              <span className="font-mono font-semibold text-foreground">
                {formatCents(parentPriceCents, intlLocale)}
              </span>
            </div>
            <div className="flex items-center gap-1.5">
              <span className="text-muted-foreground">
                {isPt ? "Alocado:" : "Allocated Sum:"}
              </span>
              <span className="font-mono font-semibold text-foreground">
                {formatCents(allocatedSum, intlLocale)}
              </span>
            </div>
            <span
              className={cn(
                "inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-semibold",
                isBalanced
                  ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                  : "bg-amber-500/15 text-amber-800 dark:text-amber-300",
              )}
            >
              {draftLineItems.length < 2
                ? isPt
                  ? "Mínimo 2 itens"
                  : "Min 2 items needed"
                : isBalanced
                  ? isPt
                    ? "Balanceado"
                    : "Balanced"
                  : `${isPt ? "Restante" : "Remaining"}: ${formatCents(difference, intlLocale)}`}
            </span>
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <Button
                id="split-add-item-btn"
                type="button"
                variant="outline"
                size="sm"
                onClick={() => addLineItem("product")}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{isPt ? "Adicionar Item" : "Add Item"}</span>
              </Button>
              <Button
                id="split-defaults-btn"
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setDefaultsOpen(true)}
              >
                <Settings2 className="h-3.5 w-3.5" />
                <span>{isPt ? "Padrões" : "Defaults"}</span>
              </Button>
              <Button
                id="split-add-discount-btn"
                type="button"
                variant="outline"
                size="sm"
                onClick={() => addLineItem("discount")}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{isPt ? "Adicionar Desconto" : "Add Discount"}</span>
              </Button>
            </div>
          </div>

          <div className="divide-y divide-border p-3">
            {draftLineItems.map((item, idx) => {
              const isDiscount = item.item_kind === "discount";
              const lineExCount = item.exchange?.exchanges.length ?? 0;
              return (
                <div
                  key={item.key}
                  data-line-item-number={idx + 1}
                  className="grid gap-2 py-2.5 first:pt-0 last:pb-0 md:grid-cols-12 md:items-center"
                >
                  <div className="md:col-span-3">
                    <Input
                      id={`li-desc-${idx}`}
                      aria-label={
                        isDiscount
                          ? isPt
                            ? "Desconto"
                            : "Discount"
                          : isPt
                            ? `Descrição do item ${idx + 1}`
                            : `Item ${idx + 1} description`
                      }
                      value={item.description}
                      placeholder={
                        isDiscount
                          ? isPt
                            ? "Desconto"
                            : "Discount"
                          : isPt
                            ? `Item ${idx + 1}`
                            : `Item ${idx + 1}`
                      }
                      onChange={(e) => {
                        const next = [...draftLineItems];
                        next[idx] = { ...item, description: e.target.value };
                        onChangeDraftLineItems(next);
                      }}
                    />
                  </div>
                  <div className="md:col-span-3">
                    <CurrencyInput
                      id={`li-price-${idx}`}
                      label={isPt ? "Valor" : "Price"}
                      hideLabel
                      compactSign
                      valueCents={item.price}
                      onChangeCents={(val) => {
                        const next = [...draftLineItems];
                        next[idx] = { ...item, price: val };
                        onChangeDraftLineItems(next);
                      }}
                    />
                  </div>
                  <div className="md:col-span-2">
                    {isDiscount ? (
                      <div className="flex h-10 items-center rounded-sm border border-border bg-muted/40 px-3 text-xs font-semibold text-muted-foreground">
                        DISCOUNT
                      </div>
                    ) : (
                      <Select
                        id={`li-cat-${idx}`}
                        ariaLabel={isPt ? `Categoria do item ${idx + 1}` : `Item ${idx + 1} category`}
                        placeholder={isPt ? "Categoria" : "Category"}
                        value={item.category_id}
                        portal
                        onValueChange={(val) => {
                          const next = [...draftLineItems];
                          next[idx] = { ...item, category_id: val };
                          onChangeDraftLineItems(next);
                        }}
                        searchable
                        options={[
                          { value: "", label: isPt ? "Nenhuma" : "None" },
                          ...categoryOptions,
                        ]}
                      />
                    )}
                  </div>
                  <div className="flex items-center gap-1 md:col-span-3">
                    {isDiscount ? (
                      <div className="h-10 flex-1" />
                    ) : (
                      <>
                        <div className="min-w-0 flex-1">
                          <Select
                            id={`li-ent-${idx}`}
                            ariaLabel={
                              isPt ? `Entidade do item ${idx + 1}` : `Item ${idx + 1} entity`
                            }
                            placeholder={isPt ? "Entidade" : "Entity"}
                            value={item.entity_id}
                            portal
                            onValueChange={(val) => {
                              const next = [...draftLineItems];
                              next[idx] = {
                                ...item,
                                entity_id: val,
                                exchange:
                                  val && val === item.entity_id ? item.exchange : undefined,
                              };
                              onChangeDraftLineItems(next);
                            }}
                            searchable
                            options={[
                              { value: "", label: isPt ? "Nenhuma" : "None" },
                              ...entityOptions,
                            ]}
                          />
                        </div>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={!item.entity_id}
                          aria-label={
                            isPt
                              ? `Detalhes do item ${idx + 1}`
                              : `Item ${idx + 1} entity details`
                          }
                          onClick={() => openSplitEntityModal(item)}
                          className="h-10 shrink-0 gap-1 px-2.5 text-xs"
                        >
                          <Users className="h-3.5 w-3.5 text-muted-foreground" />
                          <span>{isPt ? "Detalhes" : "Details"}</span>
                          {lineExCount > 0 && (
                            <span className="rounded bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-sky-700 dark:text-sky-300">
                              {lineExCount}
                            </span>
                          )}
                        </Button>
                      </>
                    )}
                  </div>
                  <div className="flex justify-end md:col-span-1">
                    <Button
                      type="button"
                      variant="destructive"
                      size="sm"
                      aria-label={`Remove line item ${idx + 1}`}
                      onClick={() =>
                        onChangeDraftLineItems(draftLineItems.filter((_, i) => i !== idx))
                      }
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      <ModalDialog
        open={defaultsOpen}
        title={isPt ? "Padrões em massa" : "Bulk Defaults"}
        onClose={() => setDefaultsOpen(false)}
      >
        <div className="space-y-4">
          <div className="space-y-1.5">
            <Label htmlFor="bulk-li-cat">{isPt ? "Categoria padrão" : "Default category"}</Label>
            <Select
              id="bulk-li-cat"
              value={bulkCatId}
              onValueChange={setBulkCatId}
              portal
              searchable
              options={[{ value: "", label: isPt ? "Nenhuma" : "None" }, ...categoryOptions]}
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="bulk-li-ent">{isPt ? "Entidade padrão" : "Default entity"}</Label>
            <Select
              id="bulk-li-ent"
              value={bulkEntId}
              onValueChange={setBulkEntId}
              portal
              searchable
              options={[{ value: "", label: isPt ? "Nenhuma" : "None" }, ...entityOptions]}
            />
          </div>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="outline" onClick={() => setDefaultsOpen(false)}>
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="button" onClick={applyBulkDefaults}>
              {isPt ? "Aplicar aos itens" : "Apply to items"}
            </Button>
          </div>
        </div>
      </ModalDialog>

      <EntityExchangeModal
        open={exchangeModalState !== null}
        mode={exchangeModalState?.mode ?? "single"}
        entity={activeExchangeEntity}
        groups={modalGroups}
        focusedGroupKey={exchangeModalState?.focusedGroupKey}
        parentInstallmentsCount={parentInstallmentsCount}
        defaultDate={(defaultDate ?? todayIsoDate()).split("T")[0] || todayIsoDate()}
        firstBillingDate={firstBillingDate}
        cardDueDateDay={cardDueDateDay}
        isCardTransaction={isCardTransaction}
        isNonCreditCard={isNonCreditCard}
        showFriendNotificationIntent={!isCardTransaction}
        onClose={() => setExchangeModalState(null)}
        onLiveChange={(results) => {
          if (!exchangeModalState) return;
          if (exchangeModalState.mode === "single") {
            const saved = results.parent;
            if (saved) {
              onChangeDraftExchanges({
                ...draftExchanges,
                [exchangeModalState.entityId]: saved,
              });
              if (saved.price_to_be_returned !== 0 || saved.exchanges.length > 0) {
                onEnsureExchangeCategory?.();
              }
            }
          } else {
            onChangeDraftLineItems(
              draftLineItems.map((item) => {
                const saved = results[item.key];
                if (!saved) return item;
                const hasExchange =
                  saved.price_to_be_returned !== 0 || saved.exchanges.length > 0;
                return {
                  ...item,
                  category_id:
                    hasExchange && exchangeCategory
                      ? String(exchangeCategory.id)
                      : item.category_id,
                  exchange: saved,
                };
              }),
            );
          }
        }}
      />
    </div>
  );
}
