import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  Link,
  Outlet,
  RouterProvider,
  createRootRoute,
  createRoute,
  createRouter,
  useNavigate,
} from "@tanstack/react-router";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { AuthProvider, useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { ConversationsPage } from "@/routes/ConversationsPage";
import { FriendsPage } from "@/routes/FriendsPage";
import { LoginPage } from "@/routes/LoginPage";
import { SettingsPage } from "@/routes/SettingsPage";
import { StatusPage } from "@/routes/StatusPage";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: false,
      staleTime: 10_000,
    },
  },
});

function ShellLayout() {
  const { isAuthenticated, me, locale, logout } = useAuth();
  const navigate = useNavigate();
  const t = getTranslations(locale);

  return (
    <div className="min-h-screen bg-background text-foreground">
      <header className="border-b border-border bg-card">
        <div className="mx-auto flex max-w-5xl items-center justify-between px-4 py-3">
          <div className="flex items-center gap-4">
            <Link to="/" className="text-base font-semibold tracking-tight">
              {t.appName}
            </Link>
            <nav className="flex items-center gap-3 text-sm text-muted-foreground">
              <Link to="/" className="hover:text-foreground">
                {t.navStatus}
              </Link>
              {isAuthenticated && (
                <>
                  <Link to="/conversations" className="hover:text-foreground">
                    {t.navInbox}
                  </Link>
                  <Link to="/friends" className="hover:text-foreground">
                    {t.navFriends}
                  </Link>
                  <Link to="/settings" className="hover:text-foreground">
                    {t.navSettings}
                  </Link>
                </>
              )}
            </nav>
          </div>
          <div className="flex items-center gap-3">
            {me?.active_context && (
              <Badge variant="secondary">{me.active_context.name}</Badge>
            )}
            {isAuthenticated ? (
              <>
                <span className="hidden text-xs text-muted-foreground sm:inline">
                  {me?.profile?.display_name ?? me?.user.email}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    logout();
                    void navigate({ to: "/login" });
                  }}
                >
                  {t.signOut}
                </Button>
              </>
            ) : (
              <Button variant="outline" size="sm" asChild>
                <Link to="/login">{t.signIn}</Link>
              </Button>
            )}
          </div>
        </div>
      </header>
      <Outlet />
    </div>
  );
}

function LoginRouteComponent() {
  const navigate = useNavigate();
  return <LoginPage onSuccess={() => void navigate({ to: "/settings" })} />;
}

function SettingsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <SettingsPage /> : <LoginRouteComponent />;
}

function FriendsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <FriendsPage /> : <LoginRouteComponent />;
}

function ConversationsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <ConversationsPage /> : <LoginRouteComponent />;
}

const rootRoute = createRootRoute({
  component: ShellLayout,
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: StatusPage,
});

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/login",
  component: LoginRouteComponent,
});

const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  component: SettingsRouteComponent,
});

const friendsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/friends",
  component: FriendsRouteComponent,
});

const conversationsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/conversations",
  component: ConversationsRouteComponent,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  loginRoute,
  settingsRoute,
  friendsRoute,
  conversationsRoute,
]);

const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <RouterProvider router={router} />
      </AuthProvider>
    </QueryClientProvider>
  );
}
