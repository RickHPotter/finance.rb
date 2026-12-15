import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useState, type ReactNode } from "react";
import {
  clearAuthStorage,
  fetchMe,
  getAccessToken,
  loginApi,
  setAccessToken,
  setRefreshToken,
  setStoredContextId,
  switchContextApi,
} from "@/lib/api";
import { normalizeLocale, type Locale } from "@/lib/i18n";
import type { AuthTokensResponse } from "@/types/generated/AuthTokensResponse";
import type { MeResponse } from "@/types/generated/MeResponse";

interface AuthContextValue {
  isAuthenticated: boolean;
  isLoading: boolean;
  me: MeResponse | null;
  locale: Locale;
  login: (email: string, password: string) => Promise<AuthTokensResponse>;
  logout: () => void;
  switchContext: (contextId: number) => Promise<void>;
  refreshMe: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [hasToken, setHasToken] = useState(() => Boolean(getAccessToken()));

  const meQuery = useQuery({
    queryKey: ["auth", "me"],
    queryFn: fetchMe,
    enabled: hasToken,
  });

  const applyTokens = (res: AuthTokensResponse) => {
    setAccessToken(res.access_token);
    setRefreshToken(res.refresh_token);
    setStoredContextId(res.active_context?.id ?? null);
    setHasToken(true);
  };

  const login = async (email: string, password: string) => {
    const res = await loginApi({ email, password });
    applyTokens(res);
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

  const me = hasToken ? (meQuery.data ?? null) : null;
  const locale = normalizeLocale(me?.profile?.locale);

  return (
    <AuthContext.Provider
      value={{
        isAuthenticated: hasToken && Boolean(me),
        isLoading: hasToken && meQuery.isLoading,
        me,
        locale,
        login,
        logout,
        switchContext,
        refreshMe,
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
