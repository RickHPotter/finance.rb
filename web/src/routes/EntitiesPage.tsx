import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ListFilter, Pencil, Trash2, Upload, User } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AvatarPicker } from "@/components/AvatarPicker";
import {
  ConfirmDeleteDialog,
  DataIndexShell,
  StatusBadge,
  TableRowActions,
  type ResourceStatusFilter,
} from "@/components/DataResourceTable";
import {
  ActiveStatusCard,
  FormActionRow,
  OutdoorInput,
} from "@/components/FormPrimitives";
import { ModalDialog } from "@/components/ModalDialog";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import {
  MonthlyTrendSection,
  PieBreakdownSection,
  ShowDashboardShell,
  ShowSectionCard,
  ShowStatCard,
  aggregateAccountBreakdowns,
  aggregateCardBreakdowns,
  aggregateCategoryBreakdowns,
} from "@/components/ShowDashboard";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  applyEntityMergeApi,
  createEntityApi,
  deleteAttachmentApi,
  deleteEntityApi,
  fetchAttachmentBlob,
  getEntity,
  listAttachments,
  listCardInstallmentIndex,
  listCashInstallmentIndex,
  listEntities,
  previewEntityMergeApi,
  updateEntityApi,
  uploadAttachmentApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { DEFAULT_AVATAR } from "@/lib/avatars";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { EntityMergePlanDto } from "@/types/generated/EntityMergePlanDto";

function EntityIconBadge({ entity }: { entity: EntityDto }) {
  const [imgFailed, setImgFailed] = useState(false);

  if (entity.avatar_name && !imgFailed) {
    return (
      <img
        src={`/avatars/${entity.avatar_name}`}
        alt={entity.entity_name}
        title={entity.avatar_name}
        onError={() => setImgFailed(true)}
        className="mx-auto size-7 rounded-full border border-border bg-white object-cover"
      />
    );
  }

  return (
    <span
      title={entity.avatar_name}
      className="inline-flex size-7 items-center justify-center rounded-full border border-border bg-muted text-xs font-semibold text-foreground"
    >
      <User className="h-3.5 w-3.5 text-muted-foreground" />
    </span>
  );
}

export function EntitiesPage({
  view = "index",
  entityId,
}: {
  view?: "index" | "new" | "show" | "edit";
  entityId?: number;
} = {}) {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { notifyError, notifySuccess } = useNotifications();
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPt = locale === "pt-BR";

  const [searchTerm, setSearchTerm] = useState("");
  const [statusFilter, setStatusFilter] = useState<ResourceStatusFilter>("all");
  const [deleteTarget, setDeleteTarget] = useState<EntityDto | null>(null);

  const [entityName, setEntityName] = useState("");
  const [avatarName, setAvatarName] = useState(DEFAULT_AVATAR);
  const [pendingAvatarFile, setPendingAvatarFile] = useState<File | null>(null);
  const [pendingAvatarPreviewUrl, setPendingAvatarPreviewUrl] = useState<string | null>(null);
  const [uploadedAvatarUrl, setUploadedAvatarUrl] = useState<string | null>(null);
  const avatarFileInputRef = useRef<HTMLInputElement | null>(null);
  const [active, setActive] = useState(true);
  const [errorText, setErrorText] = useState<string | null>(null);

  const [mergeSourceId, setMergeSourceId] = useState("");
  const [mergeDestId, setMergeDestId] = useState("");
  const [mergePlan, setMergePlan] = useState<EntityMergePlanDto | null>(null);
  const [mergeModalOpen, setMergeModalOpen] = useState(false);

  const entitiesQuery = useQuery({
    queryKey: ["entities"],
    queryFn: listEntities,
  });
  const detailQuery = useQuery({
    queryKey: ["entity", entityId],
    queryFn: () => getEntity(entityId!),
    enabled: (view === "show" || view === "edit") && entityId !== undefined,
  });
  const entityAvatarQuery = useQuery({
    queryKey: ["entity-avatar", entityId],
    queryFn: () => listAttachments("Entity", entityId!),
    enabled: (view === "show" || view === "edit") && entityId !== undefined,
  });
  const entityAttachments = Array.isArray(entityAvatarQuery.data?.attachments)
    ? entityAvatarQuery.data.attachments
    : [];
  const uploadedAvatarAttachment =
    entityAttachments.find((att) => att.name === "avatar") ?? entityAttachments[0] ?? null;

  useEffect(() => {
    if (!uploadedAvatarAttachment?.id) {
      setUploadedAvatarUrl(null);
      return;
    }
    let alive = true;
    let createdUrl: string | null = null;
    void fetchAttachmentBlob(uploadedAvatarAttachment.id, "thumb")
      .then((blob) => {
        if (!alive) return;
        createdUrl = URL.createObjectURL(blob);
        setUploadedAvatarUrl(createdUrl);
      })
      .catch(() => {
        if (alive) setUploadedAvatarUrl(null);
      });
    return () => {
      alive = false;
      if (createdUrl) URL.revokeObjectURL(createdUrl);
    };
  }, [uploadedAvatarAttachment?.id]);

  useEffect(() => {
    if (!pendingAvatarFile) {
      setPendingAvatarPreviewUrl(null);
      return;
    }
    const url = URL.createObjectURL(pendingAvatarFile);
    setPendingAvatarPreviewUrl(url);
    return () => URL.revokeObjectURL(url);
  }, [pendingAvatarFile]);

  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];
  const detail = detailQuery.data ?? entities.find((e) => e.id === entityId);

  const entCashQuery = useQuery({
    queryKey: ["cash_installments", "entity-show", entityId],
    queryFn: () => listCashInstallmentIndex({ all_month_years: true, entity_ids: [entityId!] }),
    enabled: view === "show" && entityId !== undefined,
  });
  const entCardQuery = useQuery({
    queryKey: ["card_installments", "entity-show", entityId],
    queryFn: () => listCardInstallmentIndex({ all_month_years: true, entity_ids: [entityId!] }),
    enabled: view === "show" && entityId !== undefined,
  });
  const entCashRows = entCashQuery.data?.rows ?? [];
  const entCardRows = entCardQuery.data?.rows ?? [];

  useEffect(() => {
    if (view === "new") {
      setEntityName("");
      setAvatarName(DEFAULT_AVATAR);
      setActive(true);
    } else if (view === "edit" && detail) {
      setEntityName(detail.entity_name);
      setAvatarName(detail.avatar_name || DEFAULT_AVATAR);
      setActive(detail.active);
    }
  }, [view, detail]);

  const handleErr = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const createMutation = useMutation({
    mutationFn: async () => {
      const created = await createEntityApi({ entity_name: entityName.trim() });
      if (avatarName !== DEFAULT_AVATAR || !active) {
        await updateEntityApi(created.id, {
          avatar_name: avatarName,
          active,
        });
      }
      if (pendingAvatarFile) {
        await uploadAttachmentApi("Entity", created.id, pendingAvatarFile, "avatar");
      }
      return created;
    },
    onSuccess: async () => {
      setErrorText(null);
      setEntityName("");
      setPendingAvatarFile(null);
      notifySuccess(isPt ? "Entidade criada." : "Entity created.");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
      navigate("/entities");
    },
    onError: handleErr,
  });

  const uploadEntityAvatarMutation = useMutation({
    mutationFn: async (file: File) => {
      if (uploadedAvatarAttachment) {
        await deleteAttachmentApi(uploadedAvatarAttachment.id);
      }
      return uploadAttachmentApi("Entity", entityId!, file, "avatar");
    },
    onSuccess: async () => {
      notifySuccess(isPt ? "Avatar enviado." : "Avatar uploaded.");
      await queryClient.invalidateQueries({ queryKey: ["entity-avatar", entityId] });
    },
    onError: handleErr,
  });

  const removeEntityAvatarMutation = useMutation({
    mutationFn: async () => {
      if (uploadedAvatarAttachment) {
        await deleteAttachmentApi(uploadedAvatarAttachment.id);
      }
    },
    onSuccess: async () => {
      notifySuccess(isPt ? "Avatar removido." : "Avatar removed.");
      await queryClient.invalidateQueries({ queryKey: ["entity-avatar", entityId] });
    },
    onError: handleErr,
  });

  const updateMutation = useMutation({
    mutationFn: () =>
      updateEntityApi(entityId!, {
        entity_name: entityName.trim(),
        avatar_name: avatarName,
        active,
      }),
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Entidade atualizada." : "Entity updated.");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
      await queryClient.invalidateQueries({ queryKey: ["entity", entityId] });
      navigate("/entities");
    },
    onError: handleErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteEntityApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      notifySuccess(isPt ? "Entidade excluída." : "Entity deleted.");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
      if (view === "show" || view === "edit") navigate("/entities");
    },
    onError: (err) => {
      setDeleteTarget(null);
      handleErr(err);
    },
  });

  const previewMergeMutation = useMutation({
    mutationFn: () =>
      previewEntityMergeApi(Number(mergeSourceId), {
        destination_id: Number(mergeDestId),
      }),
    onSuccess: (plan) => {
      setMergePlan(plan);
      setMergeModalOpen(true);
      setErrorText(null);
    },
    onError: handleErr,
  });

  const applyMergeMutation = useMutation({
    mutationFn: () => {
      if (!mergePlan) throw new Error("missing plan");
      return applyEntityMergeApi(mergePlan.source_id, {
        destination_id: mergePlan.destination_id,
        digest: mergePlan.digest,
        confirmed: true,
      });
    },
    onSuccess: async () => {
      setMergePlan(null);
      setMergeModalOpen(false);
      setErrorText(null);
      notifySuccess(isPt ? "Entidades mescladas com sucesso." : "Entities merged successfully.");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
    },
    onError: handleErr,
  });

  const openMergeModal = (sourceId?: number) => {
    setMergePlan(null);
    setMergeSourceId(sourceId ? String(sourceId) : "");
    setMergeDestId("");
    setMergeModalOpen(true);
  };

  const filteredEntities = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    return entities.filter((ent) => {
      if (statusFilter === "active" && !ent.active) return false;
      if (statusFilter === "inactive" && ent.active) return false;
      if (q && !ent.entity_name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [entities, searchTerm, statusFilter]);

  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const isBuiltIn = isEdit && Boolean(detail?.built_in);
    const handleSubmit = (event: FormEvent) => {
      event.preventDefault();
      if (!entityName.trim()) return;
      if (isEdit) updateMutation.mutate();
      else createMutation.mutate();
    };

    const avatarCredits = [
      {
        label: isPt ? "Ícones de pessoas (1) por" : "People icons (1) by",
        author: "Vitaly Gorbachev",
        href: "https://www.flaticon.com/authors/vitaly-gorbachev",
        title: "people icons",
      },
      {
        label: isPt ? "Ícones de pessoas (2) por" : "People icons (2) by",
        author: "Magnific",
        href: "https://www.flaticon.com/authors/magnific",
        title: "people icons",
      },
      {
        label: isPt ? "Ícones de cães e gatos por" : "Dogs and cats icons by",
        author: "Maxim Kulikov",
        href: "https://www.flaticon.com/authors/maxim-kulikov",
        title: "dogs and cats icons",
      },
      {
        label: isPt ? "Ícones de pessoas, entidades e animais por" : "People, entities and animals icons by",
        author: "Bzzrincantation",
        href: "https://www.flaticon.com/authors/bzzrincantation",
        title: "people, entities and animals icons",
      },
      {
        label: isPt ? "Ícones de países por" : "Country icons by",
        author: "Freepik",
        href: "https://www.flaticon.com/authors/freepik",
        title: "countries icons",
      },
    ];

    return (
      <>
        <FormScreenShell
          mode={isEdit ? "edit" : "new"}
          backTo="/entities"
          errorText={errorText}
        >
          <form className="space-y-6" onSubmit={handleSubmit}>
            <OutdoorInput
              id="entity-name-input"
              aria-label={t.entityNamePlaceholder}
              placeholder={t.entityNamePlaceholder}
              value={entityName}
              onChange={(e) => setEntityName(e.target.value)}
              autoFocus
              autoComplete="off"
              required
            />

            <div className="space-y-3 py-1">
              <div className="flex flex-wrap items-center justify-center gap-3">
                <input
                  ref={avatarFileInputRef}
                  type="file"
                  accept="image/png,image/jpeg"
                  className="sr-only"
                  aria-label={isPt ? "Enviar avatar personalizado" : "Upload custom avatar"}
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    e.target.value = "";
                    if (!file) return;
                    if (isEdit && entityId !== undefined) {
                      uploadEntityAvatarMutation.mutate(file);
                    } else {
                      setPendingAvatarFile(file);
                    }
                  }}
                />
                {(pendingAvatarPreviewUrl || uploadedAvatarUrl) && (
                  <img
                    src={pendingAvatarPreviewUrl ?? uploadedAvatarUrl ?? ""}
                    alt={entityName || "Entity avatar"}
                    className="size-16 rounded-full border border-border bg-white object-cover shadow-xs"
                  />
                )}
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={uploadEntityAvatarMutation.isPending}
                  onClick={() => avatarFileInputRef.current?.click()}
                >
                  <Upload className="mr-1.5 h-3.5 w-3.5" />
                  {isPt ? "Enviar foto" : "Upload avatar"}
                </Button>
                {(pendingAvatarFile || uploadedAvatarAttachment) && (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={removeEntityAvatarMutation.isPending}
                    onClick={() => {
                      if (isEdit && uploadedAvatarAttachment) {
                        removeEntityAvatarMutation.mutate();
                      } else {
                        setPendingAvatarFile(null);
                      }
                    }}
                  >
                    <Trash2 className="mr-1.5 h-3.5 w-3.5" />
                    {isPt ? "Remover foto" : "Remove avatar"}
                  </Button>
                )}
              </div>

              <div className="flex justify-center">
                <AvatarPicker value={avatarName} onChange={setAvatarName} />
              </div>
            </div>

            <ActiveStatusCard
              id="entity-active"
              checked={active}
              onChange={setActive}
              disabled={isBuiltIn}
              label={isPt ? "Ativo" : "Active"}
              description={
                isPt
                  ? "Exibir esta entidade nos seletores e lançamentos ativos."
                  : "Show this entity in active selectors and ledgers."
              }
            />

            <FormActionRow
              submitting={createMutation.isPending || updateMutation.isPending}
              deleting={deleteMutation.isPending}
              onDelete={
                isEdit && detail && !detail.built_in ? () => setDeleteTarget(detail) : undefined
              }
            />

            <div className="space-y-0.5 border-t border-border/50 pt-3 text-xs text-muted-foreground/80">
              {avatarCredits.map((credit) => (
                <div key={credit.href}>
                  <span>{credit.label} </span>
                  <a
                    href={credit.href}
                    title={credit.title}
                    target="_blank"
                    rel="noreferrer"
                    className="underline hover:text-foreground"
                  >
                    {credit.author} - Flaticon
                  </a>
                </div>
              ))}
            </div>
          </form>
        </FormScreenShell>

        {isEdit && (
          <ConfirmDeleteDialog
            open={deleteTarget !== null}
            targetName={deleteTarget?.entity_name ?? null}
            pending={deleteMutation.isPending}
            onClose={() => setDeleteTarget(null)}
            onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          />
        )}
      </>
    );
  }

  if (view === "show") {
    const categoryBreakdowns = detail
      ? aggregateCategoryBreakdowns(
          [...entCashRows, ...entCardRows],
          (catId) => `/categories/${catId}`,
          (catName, builtIn) => translateCategoryName(catName, builtIn, locale),
        )
      : [];
    const accountBreakdowns = detail
      ? aggregateAccountBreakdowns(
          entCashRows,
          (accId) => `/cash?user_bank_account_id=${accId}&entity_id=${detail.id}`,
        )
      : [];
    const cardBreakdowns = detail
      ? aggregateCardBreakdowns(
          entCardRows,
          (cardId) => `/card-transactions?user_card_id=${cardId}&entity_id=${detail.id}`,
        )
      : [];

    const canDestroyEntity =
      Boolean(detail) &&
      !detail!.built_in &&
      !detail!.friendship_id &&
      detail!.cash_transactions_count === 0 &&
      detail!.card_transactions_count === 0;

    return (
      <div className="w-full space-y-4">
        {detail ? (
          <ShowDashboardShell
            title={detail.entity_name}
            leading={
              uploadedAvatarUrl ? (
                <img
                  src={uploadedAvatarUrl}
                  alt={detail.entity_name}
                  className="size-12 shrink-0 rounded-full border border-border bg-white object-cover"
                />
              ) : detail.avatar_name ? (
                <img
                  src={`/avatars/${detail.avatar_name}`}
                  alt={detail.entity_name}
                  className="size-12 shrink-0 rounded-full border border-border bg-white object-cover"
                />
              ) : (
                <span className="inline-flex size-12 shrink-0 items-center justify-center rounded-full border border-border bg-muted">
                  <User className="h-5 w-5 text-muted-foreground" />
                </span>
              )
            }
            badges={
              <>
                <StatusBadge active={detail.active} />
                <span className="rounded-full border border-border bg-background px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                  {detail.built_in
                    ? isPt
                      ? "Interna"
                      : "Built In"
                    : isPt
                      ? "Personalizada"
                      : "Custom"}
                </span>
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/entities"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                {detail.cash_transactions_count > 0 && (
                  <SafeLink
                    to={`/cash?entity_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver em Caixa" : "View cash transactions"}
                  </SafeLink>
                )}
                {detail.card_transactions_count > 0 && (
                  <SafeLink
                    to={`/card-transactions?entity_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver em Cartão" : "View card transactions"}
                  </SafeLink>
                )}
                {!detail.built_in && (
                  <SafeLink
                    to={`/entities/${detail.id}/edit`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                    {t.editLabel}
                  </SafeLink>
                )}
                {canDestroyEntity && (
                  <button
                    type="button"
                    onClick={() => setDeleteTarget(detail)}
                    className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-md border border-red-500 bg-red-100 px-3 text-sm font-medium text-red-900 transition-colors hover:bg-red-500 hover:text-white dark:border-red-700/70 dark:bg-red-950/60 dark:text-red-200 dark:hover:bg-red-600 dark:hover:text-white"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.deleteItem}
                  </button>
                )}
              </>
            }
          >
            <ShowSectionCard title={isPt ? "Detalhes" : "Details"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <ShowStatCard label={isPt ? "Entidade" : "Entity"} value={detail.entity_name} />
                <ShowStatCard
                  label="Status"
                  value={detail.active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
                />
                <ShowStatCard
                  label={isPt ? "Tipo" : "Type"}
                  value={detail.built_in ? (isPt ? "Interna" : "Built In") : isPt ? "Personalizada" : "Custom"}
                />
                <ShowStatCard
                  label={isPt ? "Vínculo" : "Friendship"}
                  value={detail.friendship_id ? `#${detail.friendship_id}` : "-"}
                />
                <ShowStatCard
                  label={isPt ? "Transações Caixa" : "Cash Transactions"}
                  value={detail.cash_transactions_count}
                />
                <ShowStatCard
                  label={isPt ? "Total Caixa" : "Cash Total"}
                  value={formatCents(detail.cash_transactions_total, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={isPt ? "Transações Cartão" : "Card Transactions"}
                  value={detail.card_transactions_count}
                />
                <ShowStatCard
                  label={isPt ? "Total Cartão" : "Card Total"}
                  value={formatCents(detail.card_transactions_total, intlLocale)}
                  emphasis
                />
              </div>
            </ShowSectionCard>

            <ShowSectionCard title={isPt ? "Tendência de Alocação" : "Allocation Trend"}>
              <MonthlyTrendSection
                cashRows={entCashRows}
                cardRows={entCardRows}
                intlLocale={intlLocale}
                isPt={isPt}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.subCategories}>
              <PieBreakdownSection
                entries={categoryBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.bankAccountsTitle}>
              <PieBreakdownSection
                entries={accountBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.userCardsTitle}>
              <PieBreakdownSection
                entries={cardBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>
          </ShowDashboardShell>
        ) : (
          <div className="rounded-2xl border border-border bg-card p-6 text-sm text-muted-foreground">
            Loading...
          </div>
        )}
        <ConfirmDeleteDialog
          open={deleteTarget !== null}
          targetName={deleteTarget?.entity_name ?? null}
          pending={deleteMutation.isPending}
          onClose={() => setDeleteTarget(null)}
          onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
        />
      </div>
    );
  }

  const mergeableEntities = entities.filter((e) => !e.built_in && !e.friendship_id);

  return (
    <>
      <DataIndexShell
        title={t.entitiesTitle}
        newTo="/entities/new"
        newLabel={t.newEntity}
        searchTerm={searchTerm}
        onSearchChange={setSearchTerm}
        searchPlaceholder={isPt ? "Filtrar por entidade..." : "Filter by entity..."}
        statusFilter={statusFilter}
        onStatusFilterChange={setStatusFilter}
        empty={filteredEntities.length === 0}
        headers={[
          { key: "icon", label: isPt ? "Ícone" : "Icon", align: "center" },
          { key: "name", label: isPt ? "Entidade" : "Entity", align: "center" },
          { key: "status", label: "Status", align: "center" },
          { key: "card_count", label: isPt ? "Qtd. Cartão" : "Card Count", align: "right" },
          { key: "card_spent", label: isPt ? "Gasto Cartão" : "Card Spent", align: "right" },
          { key: "cash_count", label: isPt ? "Qtd. Pix" : "Cash Count", align: "right" },
          { key: "cash_spent", label: isPt ? "Gasto Pix" : "Cash Spent", align: "right" },
          { key: "actions", label: "", align: "right" },
        ]}
      >
        {filteredEntities.map((ent) => {
          const canMutate = !ent.built_in;
          const canDestroyOrMerge = !ent.built_in && !ent.friendship_id;
          return (
            <tr key={ent.id} className="hover:bg-muted/30">
              <td className="px-3 py-2.5 text-center">
                <EntityIconBadge entity={ent} />
              </td>
              <td className="px-3 py-2.5 text-center font-medium">
                <div className="flex flex-wrap items-center justify-center gap-2">
                  <SafeLink to={`/entities/${ent.id}`} className="hover:underline">
                    {ent.entity_name}
                  </SafeLink>
                  {ent.built_in && <Badge variant="secondary">Built-in</Badge>}
                  {ent.friendship_id && <Badge variant="outline">Shared friend</Badge>}
                </div>
              </td>
              <td className="px-3 py-2.5 text-center">
                <StatusBadge active={ent.active} />
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {ent.card_transactions_count > 0 ? (
                  <SafeLink
                    to={`/card-transactions?entity_id=${ent.id}`}
                    className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                  >
                    {ent.card_transactions_count}
                  </SafeLink>
                ) : (
                  <span className="text-muted-foreground">0</span>
                )}
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {formatCents(ent.card_transactions_total, intlLocale)}
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {ent.cash_transactions_count > 0 ? (
                  <SafeLink
                    to={`/cash?entity_id=${ent.id}`}
                    className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                  >
                    {ent.cash_transactions_count}
                  </SafeLink>
                ) : (
                  <span className="text-muted-foreground">0</span>
                )}
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {formatCents(ent.cash_transactions_total, intlLocale)}
              </td>
              <td className="px-3 py-2.5 text-right">
                <TableRowActions
                  showTo={`/entities/${ent.id}`}
                  editTo={canMutate ? `/entities/${ent.id}/edit` : undefined}
                  onMerge={canDestroyOrMerge ? () => openMergeModal(ent.id) : undefined}
                  onDelete={canDestroyOrMerge ? () => setDeleteTarget(ent) : undefined}
                  itemLabel={ent.entity_name}
                />
              </td>
            </tr>
          );
        })}
      </DataIndexShell>

      <ModalDialog
        open={mergeModalOpen}
        title={isPt ? "Mesclar Entidade" : "Merge Entity"}
        onClose={() => setMergeModalOpen(false)}
      >
        <div className="space-y-4 text-sm">
          <div className="grid gap-3 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="ent-merge-source">Source Entity</Label>
              <Select
                id="ent-merge-source"
                value={mergeSourceId}
                onValueChange={setMergeSourceId}
                placeholder="Select source..."
                options={[
                  { value: "", label: "Select source..." },
                  ...mergeableEntities.map((e) => ({
                    value: String(e.id),
                    label: e.entity_name,
                  })),
                ]}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="ent-merge-dest">Destination Entity</Label>
              <Select
                id="ent-merge-dest"
                value={mergeDestId}
                onValueChange={setMergeDestId}
                placeholder="Select destination..."
                options={[
                  { value: "", label: "Select destination..." },
                  ...mergeableEntities.map((e) => ({
                    value: String(e.id),
                    label: e.entity_name,
                  })),
                ]}
              />
            </div>
          </div>

          {mergePlan && (
            <div className="space-y-3">
              <div className="grid grid-cols-2 gap-3 rounded-lg border border-border bg-muted/30 p-3 text-xs sm:grid-cols-4">
                <div>
                  <div className="text-muted-foreground">Outcome</div>
                  <div className="font-semibold">{mergePlan.outcome}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Transfers</div>
                  <div className="font-mono font-semibold">{mergePlan.transfer_count}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Collapses</div>
                  <div className="font-mono font-semibold">{mergePlan.collapse_count}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Conflicts</div>
                  <div className="font-mono font-semibold">{mergePlan.conflict_count}</div>
                </div>
              </div>
              {mergePlan.reason_code && (
                <div
                  role="alert"
                  className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs font-medium text-destructive"
                >
                  {translateErrorKey(locale, mergePlan.reason_code)}
                </div>
              )}
            </div>
          )}

          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="outline" onClick={() => setMergeModalOpen(false)}>
              {t.closeLabel}
            </Button>
            <Button
              variant="secondary"
              disabled={!mergeSourceId || !mergeDestId || previewMergeMutation.isPending}
              onClick={() => previewMergeMutation.mutate()}
            >
              Preview Merge
            </Button>
            {mergePlan?.outcome === "eligible" && (
              <Button disabled={applyMergeMutation.isPending} onClick={() => applyMergeMutation.mutate()}>
                Confirm Merge
              </Button>
            )}
          </div>
        </div>
      </ModalDialog>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.entity_name ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
      />
    </>
  );
}
