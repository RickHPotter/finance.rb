import { Plus, Settings2, Trash2, User, X } from "lucide-react";
import { useState } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { ModalDialog } from "@/components/ModalDialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, type SelectOption } from "@/components/ui/select";
import { useAuth } from "@/lib/auth-context";
import { formatCents, todayIsoDate } from "@/lib/money";
import { cn } from "@/lib/utils";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { ExchangeBoundType } from "@/types/generated/ExchangeBoundType";
import type { ExchangeInputDto } from "@/types/generated/ExchangeInputDto";
import type { ExchangeType } from "@/types/generated/ExchangeType";
import type { LineItemKind } from "@/types/generated/LineItemKind";

export interface DraftLineItem {
  key: string;
  description: string;
  item_kind: LineItemKind;
  price: number;
  category_id: string;
  entity_id: string;
}

export interface DraftEntityExchange {
  entity_id: number;
  price: number;
  price_to_be_returned: number;
  exchanges: ExchangeInputDto[];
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
  isCardTransaction = true,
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
  isCardTransaction?: boolean;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";

  const [defaultsOpen, setDefaultsOpen] = useState(false);
  const [bulkCatId, setBulkCatId] = useState("");
  const [bulkEntId, setBulkEntId] = useState("");

  const [exchangeEntityId, setExchangeEntityId] = useState<number | null>(null);
  const [modalPrice, setModalPrice] = useState(0);
  const [modalReturnPrice, setModalReturnPrice] = useState(0);
  const [modalExchanges, setModalExchanges] = useState<ExchangeInputDto[]>([]);

  const categoryById = new Map(categories.map((c) => [String(c.id), c]));
  const entityById = new Map(entities.map((e) => [String(e.id), e]));

  const allocatedSum = draftLineItems.reduce((sum, item) => sum + item.price, 0);
  const difference = parentPriceCents - allocatedSum;
  const isBalanced = draftLineItems.length >= 2 && difference === 0;

  const openEntityModal = (entityId: number) => {
    const existing = draftExchanges[entityId];
    setExchangeEntityId(entityId);
    setModalPrice(existing?.price ?? parentPriceCents);
    setModalReturnPrice(existing?.price_to_be_returned ?? Math.abs(parentPriceCents));
    setModalExchanges(existing?.exchanges ?? []);
  };

  const addEmptyExchangeRow = () => {
    const defaultBound: ExchangeBoundType = isCardTransaction ? "card_bound" : "standalone";
    const defaultExType: ExchangeType = "monetary";
    setModalExchanges((prev) => [
      ...prev,
      {
        bound_type: defaultBound,
        exchange_type: defaultExType,
        price: modalReturnPrice || Math.abs(parentPriceCents),
        date: (defaultDate ?? todayIsoDate()).split("T")[0] || todayIsoDate(),
      },
    ]);
  };

  const saveEntityModal = () => {
    if (exchangeEntityId === null) return;
    onChangeDraftExchanges({
      ...draftExchanges,
      [exchangeEntityId]: {
        entity_id: exchangeEntityId,
        price: modalPrice,
        price_to_be_returned: modalReturnPrice,
        exchanges: modalExchanges,
      },
    });
    setExchangeEntityId(null);
  };

  const addLineItem = (kind: LineItemKind) => {
    const nextItem: DraftLineItem = {
      key: `li-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      description: kind === "discount" ? (isPt ? "Desconto" : "Discount") : "",
      item_kind: kind,
      price: kind === "discount" ? 0 : difference,
      category_id: bulkCatId,
      entity_id: bulkEntId,
    };
    onChangeDraftLineItems([...draftLineItems, nextItem]);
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
    exchangeEntityId !== null ? entityById.get(String(exchangeEntityId)) : undefined;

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
          {isPt ? "Compra única" : "Single Purchase"}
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
          {isPt ? "Compra dividida" : "Split Purchase"}
        </button>
      </div>

      {!splitMode ? (
        <div className="overflow-hidden rounded-lg border border-border bg-card">
          <div className="grid grid-cols-2 border-b border-border bg-muted/40 px-3 py-1.5 text-xs font-medium text-muted-foreground">
            <div>{isPt ? "Categorias" : "Categories"}</div>
            <div className="border-l border-border pl-3">{isPt ? "Entidades" : "Entities"}</div>
          </div>
          <div className="grid grid-cols-1 divide-y divide-border md:grid-cols-2 md:divide-x md:divide-y-0">
            <div className="flex min-h-14 flex-wrap items-center gap-2 p-3">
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
                      className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-semibold shadow-xs"
                      style={{
                        backgroundColor: cat.colour,
                        color: cat.resolved_text_colour,
                      }}
                    >
                      <span>{cat.category_name}</span>
                      <button
                        type="button"
                        aria-label={`Remove ${cat.category_name}`}
                        onClick={() => onRemoveCategory(id)}
                        className="cursor-pointer rounded-full p-0.5 hover:bg-black/15"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  );
                })
              )}
            </div>

            <div className="flex min-h-14 flex-wrap items-center gap-2 p-3">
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
                  return (
                    <div
                      key={id}
                      className="inline-flex items-center gap-1 rounded-lg border border-border bg-muted/30 pr-1 text-xs font-medium text-foreground"
                    >
                      <button
                        type="button"
                        onClick={() => openEntityModal(ent.id)}
                        className="inline-flex cursor-pointer items-center gap-2 px-2 py-1.5 hover:text-sky-600 dark:hover:text-sky-300"
                      >
                        {ent.avatar_name ? (
                          <img
                            src={`/avatars/${ent.avatar_name}`}
                            alt=""
                            className="size-5 rounded-full border border-border bg-white object-cover"
                          />
                        ) : (
                          <User className="h-4 w-4 text-muted-foreground" />
                        )}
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
                type="button"
                variant="outline"
                size="sm"
                onClick={() => addLineItem("discount")}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{isPt ? "Adicionar Desconto" : "Add Discount"}</span>
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setDefaultsOpen(true)}
              >
                <Settings2 className="h-3.5 w-3.5" />
                <span>{isPt ? "Padrões" : "Defaults"}</span>
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => addLineItem("product")}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{isPt ? "Adicionar Item" : "Add Item"}</span>
              </Button>
            </div>
          </div>

          <div className="divide-y divide-border p-3">
            {draftLineItems.map((item, idx) => (
              <div
                key={item.key}
                className="grid gap-3 py-2.5 first:pt-0 last:pb-0 md:grid-cols-12 md:items-end"
              >
                <div className="space-y-1 md:col-span-4">
                  <Label htmlFor={`li-desc-${idx}`}>
                    {item.item_kind === "discount"
                      ? isPt
                        ? "Desconto"
                        : "Discount"
                      : isPt
                        ? `Item ${idx + 1}`
                        : `Item ${idx + 1}`}
                  </Label>
                  <Input
                    id={`li-desc-${idx}`}
                    value={item.description}
                    placeholder={isPt ? "Descrição do item" : "Item description"}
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
                    valueCents={item.price}
                    onChangeCents={(val) => {
                      const next = [...draftLineItems];
                      next[idx] = { ...item, price: val };
                      onChangeDraftLineItems(next);
                    }}
                  />
                </div>
                <div className="space-y-1 md:col-span-2">
                  <Label htmlFor={`li-cat-${idx}`}>{isPt ? "Categoria" : "Category"}</Label>
                  <Select
                    id={`li-cat-${idx}`}
                    value={item.category_id}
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
                </div>
                <div className="space-y-1 md:col-span-2">
                  <Label htmlFor={`li-ent-${idx}`}>{isPt ? "Entidade" : "Entity"}</Label>
                  <Select
                    id={`li-ent-${idx}`}
                    value={item.entity_id}
                    onValueChange={(val) => {
                      const next = [...draftLineItems];
                      next[idx] = { ...item, entity_id: val };
                      onChangeDraftLineItems(next);
                    }}
                    searchable
                    options={[
                      { value: "", label: isPt ? "Nenhuma" : "None" },
                      ...entityOptions,
                    ]}
                  />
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
            ))}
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

      <ModalDialog
        open={exchangeEntityId !== null}
        title={
          activeExchangeEntity
            ? `${isPt ? "Intercâmbio" : "Entity Exchange"} — ${activeExchangeEntity.entity_name}`
            : isPt
              ? "Intercâmbio"
              : "Entity Exchange"
        }
        onClose={() => setExchangeEntityId(null)}
      >
        <div className="space-y-4">
          <div className="grid gap-4 sm:grid-cols-2">
            <CurrencyInput
              id="et-modal-price"
              label={isPt ? "Parcela da entidade" : "Entity share price"}
              valueCents={modalPrice}
              onChangeCents={setModalPrice}
            />
            <CurrencyInput
              id="et-modal-return"
              label={isPt ? "Valor a retornar" : "Price to be returned"}
              valueCents={modalReturnPrice}
              onChangeCents={setModalReturnPrice}
              forceIncome
            />
          </div>

          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                {isPt ? "Retornos / Intercâmbios" : "Exchanges"}
              </span>
              <Button type="button" variant="outline" size="sm" onClick={addEmptyExchangeRow}>
                <Plus className="h-3.5 w-3.5" />
                <span>{isPt ? "Adicionar retorno" : "Add exchange"}</span>
              </Button>
            </div>
            {modalExchanges.length === 0 ? (
              <p className="rounded-lg border border-border/70 bg-muted/20 px-3 py-2 text-xs text-muted-foreground">
                {isPt ? "Nenhum retorno configurado." : "No exchanges configured yet."}
              </p>
            ) : (
              <div className="space-y-2">
                {modalExchanges.map((ex, idx) => (
                  <div
                    key={idx}
                    className="grid gap-2 rounded-lg border border-border bg-muted/20 p-2.5 sm:grid-cols-12 sm:items-end"
                  >
                    <div className="space-y-1 sm:col-span-3">
                      <Label htmlFor={`ex-bound-${idx}`}>{isPt ? "Vínculo" : "Bound"}</Label>
                      <Select
                        id={`ex-bound-${idx}`}
                        value={ex.bound_type}
                        portal
                        searchable={false}
                        onValueChange={(val) => {
                          const next = [...modalExchanges];
                          next[idx] = { ...ex, bound_type: val as ExchangeBoundType };
                          setModalExchanges(next);
                        }}
                        options={[
                          { value: "standalone", label: "standalone" },
                          ...(isCardTransaction ? [{ value: "card_bound", label: "card_bound" }] : []),
                        ]}
                      />
                    </div>
                    <div className="space-y-1 sm:col-span-3">
                      <Label htmlFor={`ex-type-${idx}`}>{isPt ? "Tipo" : "Type"}</Label>
                      <Select
                        id={`ex-type-${idx}`}
                        value={ex.exchange_type}
                        portal
                        searchable={false}
                        onValueChange={(val) => {
                          const next = [...modalExchanges];
                          next[idx] = { ...ex, exchange_type: val as ExchangeType };
                          setModalExchanges(next);
                        }}
                        options={[
                          { value: "monetary", label: "monetary" },
                          { value: "non_monetary", label: "non_monetary" },
                        ]}
                      />
                    </div>
                    <div className="sm:col-span-3">
                      <CurrencyInput
                        id={`ex-price-${idx}`}
                        label={isPt ? "Valor" : "Price"}
                        valueCents={ex.price}
                        onChangeCents={(val) => {
                          const next = [...modalExchanges];
                          next[idx] = { ...ex, price: val };
                          setModalExchanges(next);
                        }}
                      />
                    </div>
                    <div className="sm:col-span-2">
                      <DatetimePickerInput
                        id={`ex-date-${idx}`}
                        label={isPt ? "Data" : "Date"}
                        value={ex.date}
                        onChange={(val) => {
                          const next = [...modalExchanges];
                          next[idx] = { ...ex, date: val.split("T")[0] || val };
                          setModalExchanges(next);
                        }}
                      />
                    </div>
                    <div className="flex justify-end sm:col-span-1">
                      <Button
                        type="button"
                        variant="destructive"
                        size="sm"
                        onClick={() =>
                          setModalExchanges(modalExchanges.filter((_, i) => i !== idx))
                        }
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="flex justify-end gap-2">
            <Button type="button" variant="outline" onClick={() => setExchangeEntityId(null)}>
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="button" onClick={saveEntityModal}>
              {isPt ? "Salvar intercâmbio" : "Save exchange"}
            </Button>
          </div>
        </div>
      </ModalDialog>
    </div>
  );
}
