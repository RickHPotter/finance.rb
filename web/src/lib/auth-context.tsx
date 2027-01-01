import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import {
  ApiClientError,
  clearAuthStorage,
  fetchMe,
  getAccessToken,
  getRefreshToken,
  isAuthPersistent,
  loginApi,
  registerApi,
  setAuthTokens,
  subscribeAuthExpired,
  switchContextApi,
  updateLocaleApi,
  updateProfileApi,
} from "@/lib/api";
import { normalizeLocale, type Locale } from "@/lib/i18n";
import {
  applyThemeToDocument,
  normalizeThemeMode,
  readStoredThemeMode,
  resolveDarkMode,
  writeStoredThemeMode,
  type ThemeMode,
} from "@/lib/theme";
import type { AuthTokensResponse } from "@/types/generated/AuthTokensResponse";
import type { MeResponse } from "@/types/generated/MeResponse";

const LOCALE_STORAGE_KEY = "finance.locale";

function readStoredLocale(): Locale {
  try {
    return normalizeLocale(window.localStorage.getItem(LOCALE_STORAGE_KEY));
  } catch {
    return "en";
  }
}

interface AuthContextValue {
  isAuthenticated: boolean;
  isLoading: boolean;
  me: MeResponse | null;
  locale: Locale;
  themeMode: ThemeMode;
  isDark: boolean;
  login: (
    email: string,
    password: string,
    rememberMe?: boolean,
  ) => Promise<AuthTokensResponse>;
  register: (payload: {
    first_name: string;
    last_name: string;
    email: string;
    password: string;
    password_confirmation: string;
    locale?: string;
  }) => Promise<AuthTokensResponse>;
  logout: () => void;
  switchContext: (contextId: number) => Promise<void>;
  refreshMe: () => Promise<void>;
  setAppLocale: (next: Locale) => Promise<void>;
  setThemeMode: (next: ThemeMode) => Promise<void>;
  toggleTheme: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [hasToken, setHasToken] = useState(
    () => Boolean(getAccessToken() || getRefreshToken()),
  );
  const [guestLocale, setGuestLocale] = useState<Locale>(() => readStoredLocale());
  const [themeMode, setThemeState] = useState<ThemeMode>(
    () => readStoredThemeMode() ?? "system",
  );

  const meQuery = useQuery({
    queryKey: ["auth", "me"],
    queryFn: fetchMe,
    enabled: hasToken,
    retry: (failureCount, err) =>
      !(err instanceof ApiClientError && err.status === 401) && failureCount < 1,
  });

  useEffect(() => {
    return subscribeAuthExpired(() => {
      setHasToken(false);
      queryClient.clear();
    });
  }, [queryClient]);

  const me = hasToken ? (meQuery.data ?? null) : null;
  const serverTheme = me?.preference?.theme;

  useEffect(() => {
    if (serverTheme) {
      const normalized = normalizeThemeMode(serverTheme);
      setThemeState(normalized);
      writeStoredThemeMode(normalized);
    }
  }, [serverTheme]);

  useEffect(() => {
    applyThemeToDocument(themeMode);
  }, [themeMode]);

  const applyTokens = (res: AuthTokensResponse, rememberMe = isAuthPersistent()) => {
    setAuthTokens(
      res.access_token,
      res.refresh_token,
      res.active_context?.id ?? null,
      rememberMe,
    );
    setHasToken(true);
  };

  const login = async (email: string, password: string, rememberMe = true) => {
    const res = await loginApi({ email, password, remember_me: rememberMe });
    applyTokens(res, rememberMe);
    await queryClient.invalidateQueries({ queryKey: ["auth", "me"] });
    return res;
  };

  const register = async (payload: {
    first_name: string;
    last_name: string;
    email: string;
    password: string;
    password_confirmation: string;
    locale?: string;
  }) => {
    const res = await registerApi(payload);
    applyTokens(res, true);
    await queryClient.invalidateQueries({ queryKey: ["auth", "me"] });
    return res;
  };

  const logout = () => {
    clearAuthStorage();
    setHasToken(false);
    queryClient.clear();
  };

  const switchContext = async (contextId: number) => {
    const res = await switchContextApi(contextId);
    applyTokens(res.auth);
    await queryClient.invalidateQueries();
  };

  const refreshMe = async () => {
    await queryClient.invalidateQueries({ queryKey: ["auth", "me"] });
  };

  const setAppLocale = async (next: Locale) => {
    setGuestLocale(next);
    try {
      window.localStorage.setItem(LOCALE_STORAGE_KEY, next);
    } catch {
      // Ignore storage failures
    }
    queryClient.setQueryData<MeResponse>(["auth", "me"], (prev) =>
      prev
        ? {
            ...prev,
            profile: prev.profile ? { ...prev.profile, locale: next } : prev.profile,
          }
        : prev,
    );
    if (hasToken) {
      try {
        await updateLocaleApi(next);
        await Promise.all([
          queryClient.invalidateQueries({ queryKey: ["auth", "me"] }),
          queryClient.invalidateQueries({ queryKey: ["profile"] }),
        ]);
      } catch {
        await queryClient.invalidateQueries({ queryKey: ["auth", "me"] });
      }
    }
  };

  const setThemeMode = async (next: ThemeMode) => {
    setThemeState(next);
    writeStoredThemeMode(next);
    applyThemeToDocument(next);
    if (hasToken) {
      await updateProfileApi({ preference: { theme: next } });
      await queryClient.invalidateQueries({ queryKey: ["auth", "me"] });
    }
  };

  const toggleTheme = async () => {
    const currentlyDark = resolveDarkMode(themeMode);
    await setThemeMode(currentlyDark ? "light" : "dark");
  };

  const locale = me?.profile?.locale
    ? normalizeLocale(me.profile.locale)
    : guestLocale;
  const isDark = resolveDarkMode(themeMode);

  return (
    <AuthContext.Provider
      value={{
        isAuthenticated: hasToken && Boolean(me),
        isLoading: hasToken && meQuery.isLoading,
        me,
        locale,
        themeMode,
        isDark,
        login,
        register,
        logout,
        switchContext,
        refreshMe,
        setAppLocale,
        setThemeMode,
        toggleTheme,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error("useAuth must be used inside AuthProvider");
  }
  return ctx;
}
