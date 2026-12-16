import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState, type FormEvent } from "react";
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
  deleteContextApi,
  deletePushSubscriptionApi,
  fetchDuePayments,
  fetchProfile,
  listContexts,
  listPushSubscriptions,
  unarchiveContextApi,
  updateProfileApi,
  upsertPushSubscriptionApi,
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
  const { locale, switchContext, refreshMe } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);

  const profileQuery = useQuery({
    queryKey: ["profile"],
    queryFn: fetchProfile,
  });

  const contextsQuery = useQuery({
    queryKey: ["contexts"],
    queryFn: listContexts,
  });

  const pushQuery = useQuery({
    queryKey: ["push-subscriptions"],
    queryFn: listPushSubscriptions,
  });

  const dueQuery = useQuery({
    queryKey: ["due-payments"],
    queryFn: fetchDuePayments,
  });

  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [profileLocale, setProfileLocale] = useState("en");
  const [timezone, setTimezone] = useState("UTC");
  const [theme, setTheme] = useState("light");
  const [landingPage, setLandingPage] = useState("cash_transactions");
  const [rowColorMode, setRowColorMode] = useState<"row_coloured" | "badges_only">("row_coloured");
  const [newContextName, setNewContextName] = useState("");
  const [sourceContextId, setSourceContextId] = useState<string>("");
  const [sourceContextInit, setSourceContextInit] = useState(false);
  const [pushEndpoint, setPushEndpoint] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  useEffect(() => {
    if (profileQuery.data?.profile) {
      setFirstName(profileQuery.data.profile.first_name ?? "");
      setLastName(profileQuery.data.profile.last_name ?? "");
      setProfileLocale(profileQuery.data.profile.locale);
      setTimezone(profileQuery.data.profile.timezone);
    }
    if (profileQuery.data?.preference) {
      setTheme(profileQuery.data.preference.theme);
      setLandingPage(profileQuery.data.preference.landing_page);
      setRowColorMode(
        profileQuery.data.preference.row_color_mode === "badges_only"
          ? "badges_only"
          : "row_coloured",
      );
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

  const upsertPushMutation = useMutation({
    mutationFn: () =>
      upsertPushSubscriptionApi({
        endpoint: pushEndpoint.trim(),
        p256dh: "browser-p256dh-placeholder",
        auth: "browser-auth-placeholder",
      }),
    onSuccess: async () => {
      setPushEndpoint("");
      notifySuccess("Push subscription registered.");
      await queryClient.invalidateQueries({ queryKey: ["push-subscriptions"] });
    },
    onError: handleApiError,
  });

  const deletePushMutation = useMutation({
    mutationFn: (id: number) => deletePushSubscriptionApi(id),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ["push-subscriptions"] });
    },
    onError: handleApiError,
  });

  const saveProfileMutation = useMutation({
    mutationFn: () =>
      updateProfileApi({
        profile: {
          first_name: firstName,
          last_name: lastName,
          locale: profileLocale,
          timezone,
        },
        preference: {
          theme,
          landing_page: landingPage,
          row_color_mode: rowColorMode,
        },
      }),
    onSuccess: async () => {
      setErrorText(null);
      setNotice(t.savedNotice);
      await queryClient.invalidateQueries({ queryKey: ["profile"] });
      await refreshMe();
    },
    onError: handleApiError,
  });

  const createContextMutation = useMutation({
    mutationFn: (payload: { name: string; source_context_id: number | null }) =>
      createContext(payload),
    onSuccess: async () => {
      setErrorText(null);
      setNewContextName("");
      await queryClient.invalidateQueries({ queryKey: ["contexts"] });
      if (view === "new") navigate("/contexts");
    },
    onError: handleApiError,
  });

  const handleSaveProfile = (event: FormEvent) => {
    event.preventDefault();
    setNotice(null);
    saveProfileMutation.mutate();
  };

  const handleCreateContext = (event: FormEvent) => {
    event.preventDefault();
    if (newContextName.trim()) {
      createContextMutation.mutate({
        name: newContextName.trim(),
        source_context_id: sourceContextId ? Number(sourceContextId) : null,
      });
    }
  };

  if (showContexts && view === "new") {
    const isPt = locale === "pt-BR";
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
      <FormScreenShell title={t.createContext} backTo="/contexts" errorText={errorText}>
        <form className="flex flex-wrap items-end gap-3" onSubmit={handleCreateContext}>
          <div className="min-w-[240px] flex-1 space-y-1">
            <Label htmlFor="new-context-name">{t.newContextPlaceholder}</Label>
            <Input
              id="new-context-name"
              placeholder={t.newContextPlaceholder}
              value={newContextName}
              onChange={(e) => setNewContextName(e.target.value)}
              required
            />
          </div>
          <div className="min-w-[220px] space-y-1">
            <Label>{isPt ? "Clonar de" : "Clone from"}</Label>
            <Select
              ariaLabel={isPt ? "Clonar de" : "Clone from"}
              searchable={false}
              value={sourceContextId}
              onValueChange={setSourceContextId}
              options={cloneOptions}
            />
          </div>
          <Button type="submit" disabled={createContextMutation.isPending}>
            {t.createContext}
          </Button>
        </form>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      {notice && (
        <Badge variant="secondary" className="w-full justify-start py-1.5">
          {notice}
        </Badge>
      )}
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      {showProfile && (
      <Card>
        <CardHeader>
          <CardTitle>{t.settingsTitle}</CardTitle>
        </CardHeader>
        <CardContent>
          <form className="grid gap-4 sm:grid-cols-2" onSubmit={handleSaveProfile}>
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
              <Label htmlFor="theme-select">{t.themeLabel}</Label>
              <Select
                id="theme-select"
                ariaLabel={t.themeLabel}
                searchable={false}
                value={theme}
                onValueChange={setTheme}
                options={[
                  { value: "system", label: "system" },
                  { value: "light", label: "light" },
                  { value: "dark", label: "dark" },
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
                options={[
                  { value: "cash_transactions", label: "cash_transactions" },
                  { value: "card_transactions", label: "card_transactions" },
                  { value: "balance", label: "balance" },
                  { value: "investments", label: "investments" },
                  { value: "budgets", label: "budgets" },
                  { value: "subscriptions", label: "subscriptions" },
                ]}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="row-color-mode-select">
                {locale === "pt-BR" ? "Cor das linhas" : "Row color mode"}
              </Label>
              <Select
                id="row-color-mode-select"
                ariaLabel={locale === "pt-BR" ? "Cor das linhas" : "Row color mode"}
                searchable={false}
                value={rowColorMode}
                onValueChange={(v) =>
                  setRowColorMode(v === "badges_only" ? "badges_only" : "row_coloured")
                }
                options={[
                  {
                    value: "row_coloured",
                    label: locale === "pt-BR" ? "Linha colorida" : "Row coloured",
                  },
                  {
                    value: "badges_only",
                    label: locale === "pt-BR" ? "Apenas badges" : "Badges only",
                  },
                ]}
              />
            </div>
            <div className="sm:col-span-2">
              <Button type="submit" disabled={saveProfileMutation.isPending}>
                {t.saveChanges}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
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
                    {ctx.archived_at && (
                      <Badge variant="outline">{t.archivedBadge}</Badge>
                    )}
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
      <>
      <Card>
        <CardHeader>
          <CardTitle>{t.duePaymentsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2 text-sm">
          <p className="text-muted-foreground">
            Overdue: {dueQuery.data?.overdue_count ?? 0} | Due today:{" "}
            {dueQuery.data?.due_today_count ?? 0} | Tomorrow: {dueQuery.data?.due_tomorrow_count ?? 0}
          </p>
          {(dueQuery.data?.items ?? []).map((item) => (
            <div key={item.installment_id} className="flex items-center justify-between rounded border border-border p-2">
              <span>
                {item.description} ({item.due_date}) <Badge variant="secondary">{item.bucket}</Badge>
              </span>
              <span className="font-mono">{formatCents(item.price)}</span>
            </div>
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t.pushTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="flex gap-2">
            <Input
              placeholder="https://fcm.googleapis.com/..."
              value={pushEndpoint}
              onChange={(e) => setPushEndpoint(e.target.value)}
            />
            <Button
              variant="secondary"
              disabled={!pushEndpoint.trim() || upsertPushMutation.isPending}
              onClick={() => upsertPushMutation.mutate()}
            >
              Add Push Endpoint
            </Button>
          </div>
          {(pushQuery.data?.subscriptions ?? []).map((sub) => (
            <div key={sub.id} className="flex items-center justify-between rounded border border-border p-2 text-xs">
              <span className="truncate">{sub.endpoint ?? `#${sub.id}`}</span>
              <Button variant="outline" size="sm" onClick={() => deletePushMutation.mutate(sub.id)}>
                {t.deleteItem}
              </Button>
            </div>
          ))}
        </CardContent>
      </Card>
      </>
      )}
    </div>
  );
}
