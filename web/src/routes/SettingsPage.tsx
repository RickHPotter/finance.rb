import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarClock, Camera, Globe2, Layers, Mail, Trash2, User as UserIcon } from "lucide-react";
import { useEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { AutoGrowTextarea, FormActionRow, OutdoorInput } from "@/components/FormPrimitives";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  archiveContextApi,
  createContext,
  deleteAttachmentApi,
  deleteContextApi,
  fetchAttachmentBlob,
  fetchDuePayments,
  fetchProfile,
  listAttachments,
  listContexts,
  listUserBankAccounts,
  listUserCards,
  unarchiveContextApi,
  updateProfileApi,
  uploadAttachmentApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";

export function SettingsPage({
  section = "all",
  view = "index",
}: {
  section?: "all" | "profile" | "contexts";
  view?: "index" | "new";
} = {}) {
  const showProfile = section === "all" || section === "profile";
  const showContexts = section === "all" || section === "contexts";
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { locale, me, switchContext, refreshMe } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const isPt = locale === "pt-BR";

  const profileQuery = useQuery({
    queryKey: ["profile"],
    queryFn: fetchProfile,
    enabled: showProfile,
  });

  const contextsQuery = useQuery({
    queryKey: ["contexts"],
    queryFn: listContexts,
    enabled: showContexts,
  });

  const dueQuery = useQuery({
    queryKey: ["due-payments"],
    queryFn: fetchDuePayments,
    enabled: showProfile,
  });

  const bankAccountsQuery = useQuery({
    queryKey: ["user-bank-accounts"],
    queryFn: listUserBankAccounts,
    enabled: showProfile,
  });

  const userCardsQuery = useQuery({
    queryKey: ["user-cards"],
    queryFn: listUserCards,
    enabled: showProfile,
  });

  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [profileLocale, setProfileLocale] = useState("en");
  const [timezone, setTimezone] = useState("UTC");
  const [sex, setSex] = useState("not_specified");
  const [theme, setTheme] = useState("light");
  const [landingPage, setLandingPage] = useState("cash_transactions");
  const [rowColorMode, setRowColorMode] = useState<"row_coloured" | "badges_only">("row_coloured");
  const [exchangeBoundType, setExchangeBoundType] = useState<"standalone" | "card_bound">(
    "standalone",
  );
  const [defaultCashBankAccountId, setDefaultCashBankAccountId] = useState<string>("");
  const [defaultCashDateOrder, setDefaultCashDateOrder] = useState<
    "cash_installment_date" | "cash_transaction_date"
  >("cash_installment_date");
  const [defaultCardDateOrder, setDefaultCardDateOrder] = useState<
    "card_installment_date" | "card_transaction_date"
  >("card_installment_date");
  const [region, setRegion] = useState<"br" | "us" | "iso">("br");
  const [timeFormat, setTimeFormat] = useState<"24h" | "12h">("24h");

  const [newContextName, setNewContextName] = useState("");
  const [newContextDescription, setNewContextDescription] = useState("");
  const [sourceContextId, setSourceContextId] = useState<string>("");
  const [sourceContextInit, setSourceContextInit] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const avatarInputRef = useRef<HTMLInputElement | null>(null);
  const [avatarObjectUrl, setAvatarObjectUrl] = useState<string | null>(null);

  const profileId = profileQuery.data?.profile?.id ?? me?.profile?.id ?? null;

  const avatarQuery = useQuery({
    queryKey: ["profile-avatar", profileId],
    queryFn: () => listAttachments("UserProfile", profileId!),
    enabled: showProfile && profileId !== null,
  });

  const avatarAttachment =
    avatarQuery.data?.attachments.find((att) => att.name === "avatar") ??
    avatarQuery.data?.attachments[0] ??
    null;

  useEffect(() => {
    if (!avatarAttachment?.id) {
      setAvatarObjectUrl(null);
      return;
    }
    let active = true;
    let createdUrl: string | null = null;
    void fetchAttachmentBlob(avatarAttachment.id, "thumb")
      .then((blob) => {
        if (!active) return;
        createdUrl = URL.createObjectURL(blob);
        setAvatarObjectUrl(createdUrl);
      })
      .catch(() => {
        if (active) setAvatarObjectUrl(null);
      });
    return () => {
      active = false;
      if (createdUrl) {
        URL.revokeObjectURL(createdUrl);
      }
    };
  }, [avatarAttachment?.id]);

  useEffect(() => {
    if (profileQuery.data?.profile) {
      setFirstName(profileQuery.data.profile.first_name ?? "");
      setLastName(profileQuery.data.profile.last_name ?? "");
      setProfileLocale(profileQuery.data.profile.locale);
      setTimezone(profileQuery.data.profile.timezone);
      setSex(profileQuery.data.profile.sex || "not_specified");
    }
    if (profileQuery.data?.preference) {
      setTheme(profileQuery.data.preference.theme);
      setLandingPage(profileQuery.data.preference.landing_page);
      setRowColorMode(
        profileQuery.data.preference.row_color_mode === "badges_only"
          ? "badges_only"
          : "row_coloured",
      );
      setExchangeBoundType(
        profileQuery.data.preference.exchange_default_bound_type === "card_bound"
          ? "card_bound"
          : "standalone",
      );
      setDefaultCashBankAccountId(
        profileQuery.data.preference.default_cash_transaction_user_bank_account_id
          ? String(profileQuery.data.preference.default_cash_transaction_user_bank_account_id)
          : "",
      );
      setDefaultCashDateOrder(
        profileQuery.data.preference.default_cash_transaction_date_order === "cash_transaction_date"
          ? "cash_transaction_date"
          : "cash_installment_date",
      );
      setDefaultCardDateOrder(
        profileQuery.data.preference.default_card_transaction_date_order === "card_transaction_date"
          ? "card_transaction_date"
          : "card_installment_date",
      );
      setRegion(
        profileQuery.data.preference.region === "us"
          ? "us"
          : profileQuery.data.preference.region === "iso"
            ? "iso"
            : "br",
      );
      setTimeFormat(profileQuery.data.preference.time_format === "12h" ? "12h" : "24h");
    }
  }, [profileQuery.data]);

  useEffect(() => {
    if (sourceContextInit || !contextsQuery.data?.contexts) return;
    const list = contextsQuery.data.contexts;
    const mainCtx = list.find((c) => c.main);
    const defaultId = contextsQuery.data.active_context_id || mainCtx?.id || list[0]?.id;
    if (defaultId) {
      setSourceContextId(String(defaultId));
      setSourceContextInit(true);
    }
  }, [contextsQuery.data, sourceContextInit]);

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const saveProfileMutation = useMutation({
    mutationFn: () =>
      updateProfileApi({
        profile: {
          first_name: firstName,
          last_name: lastName,
          locale: profileLocale,
          timezone,
          sex,
        },
        preference: {
          theme,
          landing_page: landingPage,
          row_color_mode: rowColorMode,
          exchange_default_bound_type: exchangeBoundType,
          default_cash_transaction_user_bank_account_id: defaultCashBankAccountId
            ? Number(defaultCashBankAccountId)
            : null,
          default_cash_transaction_date_order: defaultCashDateOrder,
          default_card_transaction_date_order: defaultCardDateOrder,
          region,
          time_format: timeFormat,
        },
      }),
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(t.savedNotice);
      await queryClient.invalidateQueries({ queryKey: ["profile"] });
      await refreshMe();
    },
    onError: handleApiError,
  });

  const uploadAvatarMutation = useMutation({
    mutationFn: async (file: File) => {
      if (profileId === null) {
        throw new Error("Profile not loaded");
      }
      if (avatarAttachment) {
        await deleteAttachmentApi(avatarAttachment.id);
      }
      return uploadAttachmentApi("UserProfile", profileId, file, "avatar");
    },
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["profile-avatar", profileId] });
      notifySuccess(isPt ? "Foto de perfil atualizada." : "Profile picture updated.");
    },
    onError: handleApiError,
  });

  const removeAvatarMutation = useMutation({
    mutationFn: async () => {
      if (!avatarAttachment) return;
      await deleteAttachmentApi(avatarAttachment.id);
    },
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["profile-avatar", profileId] });
      notifySuccess(isPt ? "Foto de perfil removida." : "Profile picture removed.");
    },
    onError: handleApiError,
  });

  const handleAvatarFileChange = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    uploadAvatarMutation.mutate(file);
  };

  const createContextMutation = useMutation({
    mutationFn: (payload: { name: string; description?: string; source_context_id: number | null }) =>
      createContext(payload),
    onSuccess: async () => {
      setErrorText(null);
      setNewContextName("");
      setNewContextDescription("");
      notifySuccess(isPt ? "Contexto criado." : "Context created.");
      await queryClient.invalidateQueries({ queryKey: ["contexts"] });
      if (view === "new") navigate("/contexts");
    },
    onError: handleApiError,
  });

  const handleSaveProfile = (event: FormEvent) => {
    event.preventDefault();
    saveProfileMutation.mutate();
  };

  const handleCreateContext = (event: FormEvent) => {
    event.preventDefault();
    if (newContextName.trim()) {
      createContextMutation.mutate({
        name: newContextName.trim(),
        description: newContextDescription.trim() || undefined,
        source_context_id: sourceContextId ? Number(sourceContextId) : null,
      });
    }
  };

  if (showContexts && view === "new") {
    const cloneOptions = [
      ...(contextsQuery.data?.contexts ?? [])
        .filter((c) => !c.archived_at)
        .map((c) => ({ value: String(c.id), label: c.name })),
      {
        value: "",
        label: isPt ? "Contexto vazio (sem clonar)" : "Empty context (no clone)",
      },
    ];
    return (
      <FormScreenShell mode="new" backTo="/contexts" errorText={errorText}>
        <form className="space-y-4" onSubmit={handleCreateContext}>
          <OutdoorInput
            id="new-context-name"
            aria-label={t.newContextPlaceholder}
            placeholder={t.newContextPlaceholder}
            value={newContextName}
            onChange={(e) => setNewContextName(e.target.value)}
            autoFocus
            required
          />

          <AutoGrowTextarea
            id="new-context-description"
            aria-label={isPt ? "Descrição" : "Description"}
            placeholder={isPt ? "Descrição..." : "Description..."}
            value={newContextDescription}
            onChange={(e) => setNewContextDescription(e.target.value)}
          />

          <div className="space-y-1">
            <Label>{isPt ? "Clonar de" : "Clone from"}</Label>
            <Select
              ariaLabel={isPt ? "Clonar de" : "Clone from"}
              searchable={false}
              value={sourceContextId}
              onValueChange={setSourceContextId}
              options={cloneOptions}
              triggerClassName="rounded-sm"
            />
          </div>

          <FormActionRow
            submitting={createContextMutation.isPending}
            submitLabel={t.createContext}
          />
        </form>
      </FormScreenShell>
    );
  }

  const liveDisplayName =
    [firstName.trim(), lastName.trim()].filter(Boolean).join(" ") ||
    me?.profile?.display_name ||
    me?.user.email ||
    "User";
  const initials = liveDisplayName
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? "")
    .join("");

  const landingOptions = [
    { value: "cash_transactions", label: isPt ? "Caixa (PIX)" : "Cash Transactions" },
    { value: "card_transactions", label: isPt ? "Cartões" : "Card Transactions" },
    { value: "balance", label: isPt ? "Balanço" : "Balance" },
    { value: "investments", label: isPt ? "Investimentos" : "Investments" },
    { value: "budgets", label: isPt ? "Orçamentos" : "Budgets" },
    { value: "subscriptions", label: isPt ? "Assinaturas" : "Subscriptions" },
    ...(userCardsQuery.data ?? []).map((card) => ({
      value: `card_transactions_${card.id}`,
      label: isPt ? `Cartão: ${card.name}` : `Card: ${card.name}`,
    })),
  ];

  const bankAccountOptions = [
    { value: "", label: isPt ? "Nenhuma (selecionar manualmente)" : "None (select manually)" },
    ...(bankAccountsQuery.data ?? []).map((acc) => ({
      value: String(acc.id),
      label: acc.name ?? acc.bank_name,
    })),
  ];

  const dueItems = dueQuery.data?.items ?? [];
  const bucketBadge = (bucket: string) => {
    if (bucket === "overdue") {
      return {
        label: isPt ? "Atrasado" : "Overdue",
        className:
          "border-rose-300 bg-rose-100 text-rose-800 dark:border-rose-500/40 dark:bg-rose-950/60 dark:text-rose-200",
      };
    }
    if (bucket === "due_today") {
      return {
        label: isPt ? "Vence hoje" : "Due today",
        className:
          "border-amber-300 bg-amber-100 text-amber-900 dark:border-amber-500/40 dark:bg-amber-950/60 dark:text-amber-200",
      };
    }
    return {
      label: isPt ? "Amanhã" : "Tomorrow",
      className:
        "border-sky-300 bg-sky-100 text-sky-900 dark:border-sky-500/40 dark:bg-sky-950/60 dark:text-sky-200",
    };
  };

  return (
    <div className="w-full space-y-6">
      {showProfile && (
        <>
          <Card>
            <CardContent className="flex flex-wrap items-center justify-between gap-4 pt-6">
              <div className="flex items-center gap-4">
                <div
                  aria-hidden={!avatarObjectUrl}
                  className="flex size-14 shrink-0 items-center justify-center overflow-hidden rounded-full border border-border bg-secondary text-lg font-bold tracking-wide text-foreground"
                >
                  {avatarObjectUrl ? (
                    <img
                      src={avatarObjectUrl}
                      alt={liveDisplayName}
                      className="size-14 rounded-full object-cover"
                    />
                  ) : (
                    initials || <UserIcon className="size-6" />
                  )}
                </div>
                <div className="min-w-0 space-y-1">
                  <h2 className="truncate text-xl font-bold tracking-tight text-foreground">
                    {liveDisplayName}
                  </h2>
                  {me?.user.email && (
                    <p className="flex items-center gap-1.5 truncate text-sm text-muted-foreground">
                      <Mail className="size-3.5 shrink-0" />
                      <span className="truncate">{me.user.email}</span>
                    </p>
                  )}
                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    <input
                      ref={avatarInputRef}
                      type="file"
                      accept="image/png,image/jpeg,image/webp,image/gif"
                      className="hidden"
                      aria-label={isPt ? "Enviar foto de perfil" : "Upload profile picture"}
                      onChange={handleAvatarFileChange}
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      className="h-7 gap-1.5 px-2.5 text-xs"
                      disabled={
                        profileId === null ||
                        uploadAvatarMutation.isPending ||
                        removeAvatarMutation.isPending
                      }
                      onClick={() => avatarInputRef.current?.click()}
                    >
                      <Camera className="size-3.5" />
                      <span>
                        {isPt
                          ? avatarAttachment
                            ? "Alterar foto"
                            : "Enviar foto"
                          : avatarAttachment
                            ? "Change photo"
                            : "Upload photo"}
                      </span>
                    </Button>
                    {avatarAttachment && (
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 gap-1 px-2 text-xs text-muted-foreground hover:text-destructive"
                        disabled={
                          uploadAvatarMutation.isPending || removeAvatarMutation.isPending
                        }
                        onClick={() => removeAvatarMutation.mutate()}
                      >
                        <Trash2 className="size-3.5" />
                        <span>{isPt ? "Remover" : "Remove"}</span>
                      </Button>
                    )}
                  </div>
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {me?.active_context && (
                  <Badge variant="secondary" className="gap-1.5 px-2.5 py-1 text-xs">
                    <Layers className="size-3" />
                    <span>{me.active_context.name}</span>
                  </Badge>
                )}
                <Badge variant="outline" className="gap-1.5 px-2.5 py-1 text-xs">
                  <Globe2 className="size-3" />
                  <span>
                    {profileLocale} · {timezone} · {region.toUpperCase()} · {timeFormat}
                  </span>
                </Badge>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>{t.settingsTitle}</CardTitle>
            </CardHeader>
            <CardContent>
              <form className="space-y-6" onSubmit={handleSaveProfile}>
                <section className="space-y-3">
                  <h3 className="border-b border-border pb-1.5 text-xs font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {isPt ? "Identidade & Região" : "Identity & Region"}
                  </h3>
                  <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    <div className="space-y-1.5">
                      <Label htmlFor="first-name">{t.firstName}</Label>
                      <Input
                        id="first-name"
                        value={firstName}
                        onChange={(e) => setFirstName(e.target.value)}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="last-name">{t.lastName}</Label>
                      <Input
                        id="last-name"
                        value={lastName}
                        onChange={(e) => setLastName(e.target.value)}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="sex-select">{isPt ? "Gênero" : "Sex"}</Label>
                      <Select
                        id="sex-select"
                        ariaLabel={isPt ? "Gênero" : "Sex"}
                        searchable={false}
                        value={sex}
                        onValueChange={setSex}
                        options={[
                          {
                            value: "not_specified",
                            label: isPt ? "Não especificado" : "Not specified",
                          },
                          { value: "masculine", label: isPt ? "Masculino" : "Masculine" },
                          { value: "feminine", label: isPt ? "Feminino" : "Feminine" },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="locale-select">{t.localeLabel}</Label>
                      <Select
                        id="locale-select"
                        ariaLabel={t.localeLabel}
                        searchable={false}
                        value={profileLocale}
                        onValueChange={setProfileLocale}
                        options={[
                          { value: "en", label: "English (en)" },
                          { value: "pt-BR", label: "Português (pt-BR)" },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="timezone-input">{t.timezoneLabel}</Label>
                      <Input
                        id="timezone-input"
                        value={timezone}
                        onChange={(e) => setTimezone(e.target.value)}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="region-select">{t.regionLabel}</Label>
                      <Select
                        id="region-select"
                        ariaLabel={t.regionLabel}
                        searchable={false}
                        value={region}
                        onValueChange={(v) =>
                          setRegion(v === "us" ? "us" : v === "iso" ? "iso" : "br")
                        }
                        options={[
                          { value: "br", label: "BR (DD/MM/YYYY, 1.234,56)" },
                          { value: "us", label: "US (MM/DD/YYYY, 1,234.56)" },
                          { value: "iso", label: "ISO (YYYY-MM-DD, 1,234.56)" },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="time-format-select">{t.timeFormatLabel}</Label>
                      <Select
                        id="time-format-select"
                        ariaLabel={t.timeFormatLabel}
                        searchable={false}
                        value={timeFormat}
                        onValueChange={(v) => setTimeFormat(v === "12h" ? "12h" : "24h")}
                        options={[
                          { value: "24h", label: "24h (23:59)" },
                          { value: "12h", label: "12h (11:59 PM)" },
                        ]}
                      />
                    </div>
                  </div>
                </section>

                <section className="space-y-3">
                  <h3 className="border-b border-border pb-1.5 text-xs font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {isPt ? "Preferências Financeiras & Exibição" : "Finance & Display Preferences"}
                  </h3>
                  <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    <div className="space-y-1.5">
                      <Label htmlFor="theme-select">{t.themeLabel}</Label>
                      <Select
                        id="theme-select"
                        ariaLabel={t.themeLabel}
                        searchable={false}
                        value={theme}
                        onValueChange={setTheme}
                        options={[
                          { value: "system", label: isPt ? "Sistema" : "System" },
                          { value: "light", label: isPt ? "Claro" : "Light" },
                          { value: "dark", label: isPt ? "Escuro" : "Dark" },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="landing-select">{t.landingPageLabel}</Label>
                      <Select
                        id="landing-select"
                        ariaLabel={t.landingPageLabel}
                        searchable={false}
                        value={landingPage}
                        onValueChange={setLandingPage}
                        options={landingOptions}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="row-color-mode-select">
                        {isPt ? "Cor das linhas" : "Row color mode"}
                      </Label>
                      <Select
                        id="row-color-mode-select"
                        ariaLabel={isPt ? "Cor das linhas" : "Row color mode"}
                        searchable={false}
                        value={rowColorMode}
                        onValueChange={(v) =>
                          setRowColorMode(v === "badges_only" ? "badges_only" : "row_coloured")
                        }
                        options={[
                          {
                            value: "row_coloured",
                            label: isPt ? "Linha colorida" : "Row coloured",
                          },
                          {
                            value: "badges_only",
                            label: isPt ? "Apenas badges" : "Badges only",
                          },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="exchange-bound-select">
                        {isPt ? "Tipo padrão de rateio" : "Default exchange type"}
                      </Label>
                      <Select
                        id="exchange-bound-select"
                        ariaLabel={isPt ? "Tipo padrão de rateio" : "Default exchange type"}
                        searchable={false}
                        value={exchangeBoundType}
                        onValueChange={(v) =>
                          setExchangeBoundType(v === "card_bound" ? "card_bound" : "standalone")
                        }
                        options={[
                          { value: "standalone", label: isPt ? "Avulso (Standalone)" : "Standalone" },
                          {
                            value: "card_bound",
                            label: isPt ? "Vinculado ao cartão" : "Card-bound",
                          },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="default-cash-bank-select">
                        {isPt ? "Conta padrão (Caixa)" : "Default cash bank account"}
                      </Label>
                      <Select
                        id="default-cash-bank-select"
                        ariaLabel={isPt ? "Conta padrão (Caixa)" : "Default cash bank account"}
                        searchable={false}
                        value={defaultCashBankAccountId}
                        onValueChange={setDefaultCashBankAccountId}
                        options={bankAccountOptions}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="cash-date-order-select">
                        {isPt ? "Ordenação de data (Caixa)" : "Default cash date order"}
                      </Label>
                      <Select
                        id="cash-date-order-select"
                        ariaLabel={isPt ? "Ordenação de data (Caixa)" : "Default cash date order"}
                        searchable={false}
                        value={defaultCashDateOrder}
                        onValueChange={(v) =>
                          setDefaultCashDateOrder(
                            v === "cash_transaction_date"
                              ? "cash_transaction_date"
                              : "cash_installment_date",
                          )
                        }
                        options={[
                          {
                            value: "cash_installment_date",
                            label: isPt ? "Data da parcela" : "Installment date",
                          },
                          {
                            value: "cash_transaction_date",
                            label: isPt ? "Data da transação" : "Transaction date",
                          },
                        ]}
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="card-date-order-select">
                        {isPt ? "Ordenação de data (Cartão)" : "Default card date order"}
                      </Label>
                      <Select
                        id="card-date-order-select"
                        ariaLabel={isPt ? "Ordenação de data (Cartão)" : "Default card date order"}
                        searchable={false}
                        value={defaultCardDateOrder}
                        onValueChange={(v) =>
                          setDefaultCardDateOrder(
                            v === "card_transaction_date"
                              ? "card_transaction_date"
                              : "card_installment_date",
                          )
                        }
                        options={[
                          {
                            value: "card_installment_date",
                            label: isPt ? "Data da parcela" : "Installment date",
                          },
                          {
                            value: "card_transaction_date",
                            label: isPt ? "Data da transação" : "Transaction date",
                          },
                        ]}
                      />
                    </div>
                  </div>
                </section>

                <div>
                  <Button type="submit" disabled={saveProfileMutation.isPending}>
                    {t.saveChanges}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </>
      )}

      {showContexts && (
        <Card>
          <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
            <CardTitle>{t.contextsTitle}</CardTitle>
            <IndexActionLink to="/contexts/new" label={t.newContext} />
          </CardHeader>
          <CardContent>
            <ul className="divide-y divide-border rounded-md border border-border">
              {contextsQuery.data?.contexts.map((ctx) => {
                const isActive = ctx.id === contextsQuery.data?.active_context_id;
                return (
                  <li
                    key={ctx.id}
                    className="flex flex-wrap items-center justify-between gap-2 p-3 text-sm"
                  >
                    <div className="flex items-center gap-2">
                      <span className="font-medium">{ctx.name}</span>
                      {ctx.main && <Badge variant="secondary">{t.mainBadge}</Badge>}
                      {ctx.archived_at && <Badge variant="outline">{t.archivedBadge}</Badge>}
                      {isActive && <Badge>{t.activeContext}</Badge>}
                    </div>
                    <div className="flex items-center gap-2">
                      {!isActive && !ctx.archived_at && (
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => {
                            void switchContext(ctx.id).then(() =>
                              queryClient.invalidateQueries({ queryKey: ["contexts"] }),
                            );
                          }}
                        >
                          {t.switchContext}
                        </Button>
                      )}
                      {!ctx.main && !ctx.archived_at && (
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => {
                            void archiveContextApi(ctx.id).then(() =>
                              queryClient.invalidateQueries({ queryKey: ["contexts"] }),
                            );
                          }}
                        >
                          {t.archiveContext}
                        </Button>
                      )}
                      {!ctx.main && ctx.archived_at && (
                        <>
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => {
                              void unarchiveContextApi(ctx.id).then(() =>
                                queryClient.invalidateQueries({ queryKey: ["contexts"] }),
                              );
                            }}
                          >
                            {t.unarchiveContext}
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => {
                              void deleteContextApi(ctx.id).then(() =>
                                queryClient.invalidateQueries({ queryKey: ["contexts"] }),
                              );
                            }}
                          >
                            {t.deleteContext}
                          </Button>
                        </>
                      )}
                    </div>
                  </li>
                );
              })}
            </ul>
          </CardContent>
        </Card>
      )}

      {showProfile && (
        <Card>
          <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
            <CardTitle className="flex items-center gap-2">
              <CalendarClock className="size-4 text-muted-foreground" />
              <span>{t.duePaymentsTitle}</span>
            </CardTitle>
            <div className="flex flex-wrap items-center gap-2 text-xs font-semibold">
              <span className="inline-flex items-center gap-1 rounded-full border border-rose-300 bg-rose-50 px-2.5 py-0.5 text-rose-800 dark:border-rose-500/40 dark:bg-rose-950/50 dark:text-rose-200">
                {isPt ? "Atrasados" : "Overdue"}: {dueQuery.data?.overdue_count ?? 0}
              </span>
              <span className="inline-flex items-center gap-1 rounded-full border border-amber-300 bg-amber-50 px-2.5 py-0.5 text-amber-900 dark:border-amber-500/40 dark:bg-amber-950/50 dark:text-amber-200">
                {isPt ? "Hoje" : "Due today"}: {dueQuery.data?.due_today_count ?? 0}
              </span>
              <span className="inline-flex items-center gap-1 rounded-full border border-sky-300 bg-sky-50 px-2.5 py-0.5 text-sky-900 dark:border-sky-500/40 dark:bg-sky-950/50 dark:text-sky-200">
                {isPt ? "Amanhã" : "Tomorrow"}: {dueQuery.data?.due_tomorrow_count ?? 0}
              </span>
            </div>
          </CardHeader>
          <CardContent className="space-y-2 text-sm">
            {dueItems.length === 0 ? (
              <div className="rounded-md border border-dashed border-border p-4 text-center text-xs text-muted-foreground">
                {isPt
                  ? "Nenhum vencimento pendente para ontem, hoje ou amanhã."
                  : "No pending due payments for overdue, today, or tomorrow."}
              </div>
            ) : (
              <ul className="divide-y divide-border rounded-md border border-border">
                {dueItems.map((item) => {
                  const badge = bucketBadge(item.bucket);
                  return (
                    <li key={item.installment_id}>
                      <button
                        type="button"
                        onClick={() => navigate(`/cash-transactions/${item.cash_transaction_id}/edit`)}
                        className="flex w-full items-center justify-between gap-3 px-3 py-2.5 text-left transition hover:bg-secondary/60"
                      >
                        <div className="flex min-w-0 items-center gap-2.5">
                          <span
                            className={`inline-flex shrink-0 items-center rounded-full border px-2 py-0.5 text-[11px] font-semibold ${badge.className}`}
                          >
                            {badge.label}
                          </span>
                          <div className="min-w-0">
                            <div className="truncate font-medium text-foreground">
                              {item.description}
                            </div>
                            <div className="text-xs text-muted-foreground">{item.due_date}</div>
                          </div>
                        </div>
                        <span className="shrink-0 font-mono text-sm font-semibold tabular-nums text-foreground">
                          {formatCents(item.price)}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </CardContent>
        </Card>
      )}
    </div>
  );
}
