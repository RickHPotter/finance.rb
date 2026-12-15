import { useState } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  Navigate,
  Outlet,
  RouterProvider,
  createRootRoute,
  createRoute,
  createRouter,
  useNavigate,
  useRouterState,
} from "@tanstack/react-router";
import { AppShell } from "@/components/AppShell";
import { AppTabs } from "@/components/AppTabs";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { AuthProvider, useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { NotificationProvider } from "@/lib/notifications";
import { AuditsPage } from "@/routes/AuditsPage";
import { BudgetsPage } from "@/routes/BudgetsPage";
import { CardTransactionsPage } from "@/routes/CardTransactionsPage";
import { CardsAccountsPage } from "@/routes/CardsAccountsPage";
import { CashTransactionsPage } from "@/routes/CashTransactionsPage";
import { CategoriesPage } from "@/routes/CategoriesPage";
import { ConversationsPage } from "@/routes/ConversationsPage";
import { EntitiesPage } from "@/routes/EntitiesPage";
import { ExchangesPage } from "@/routes/ExchangesPage";
import { FiscalImportsPage } from "@/routes/FiscalImportsPage";
import { FriendsPage } from "@/routes/FriendsPage";
import { LineItemsPage } from "@/routes/LineItemsPage";
import { LoginPage } from "@/routes/LoginPage";
import { MonthlyAnalysisPage } from "@/routes/MonthlyAnalysisPage";
import { PiggyBanksPage } from "@/routes/PiggyBanksPage";
import { SettingsPage } from "@/routes/SettingsPage";
import { StatusPage } from "@/routes/StatusPage";
import { SubscriptionsPage } from "@/routes/SubscriptionsPage";

function resolveLandingPath(landingPage?: string | null): string {
  switch (landingPage) {
    case "card_transactions":
      return "/card-transactions";
    case "balance":
    case "balances":
      return "/analysis";
    case "investments":
      return "/piggy-banks";
    case "budgets":
      return "/budgets";
    case "subscriptions":
      return "/subscriptions";
    case "cash_transactions":
    default:
      return "/cash";
  }
}

function ShellLayout() {
  const { isAuthenticated, isLoading } = useAuth();
  const pathname = useRouterState({ select: (s) => s.location.pathname });

  const isAuthScreen =
    pathname === "/login" ||
    (!isLoading &&
      !isAuthenticated &&
      pathname !== "/healthcheck" &&
      pathname !== "/donate");

  return (
    <AppShell
      isAuthScreen={isAuthScreen}
      navSlot={isAuthenticated ? <AppTabs /> : undefined}
    >
      <Outlet />
    </AppShell>
  );
}

function LandingRouteComponent() {
  const { isAuthenticated, isLoading, me } = useAuth();
  if (isLoading) {
    return null;
  }
  if (!isAuthenticated) {
    return <LoginRouteComponent />;
  }
  return <Navigate to={resolveLandingPath(me?.preference?.landing_page)} replace />;
}

function ProtectedRoute({ children }: { children: React.ReactNode }) {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <>{children}</> : <LoginRouteComponent />;
}

function LoginRouteComponent() {
  const navigate = useNavigate();
  const { me } = useAuth();
  return (
    <LoginPage
      onSuccess={() =>
        void navigate({ to: resolveLandingPath(me?.preference?.landing_page) })
      }
    />
  );
}

function DonateRouteComponent() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  return (
    <main className="mx-auto max-w-2xl space-y-4 px-4 py-8 text-left">
      <Card>
        <CardHeader>
          <CardTitle>{t.donateTitle}</CardTitle>
        </CardHeader>
        <CardContent className="text-sm text-muted-foreground">
          {t.donateSubtitle}
        </CardContent>
      </Card>
    </main>
  );
}

const rootRoute = createRootRoute({
  component: ShellLayout,
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: LandingRouteComponent,
});

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/login",
  component: LoginRouteComponent,
});

const healthcheckRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/healthcheck",
  component: StatusPage,
});

const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  component: () => (
    <ProtectedRoute>
      <SettingsPage section="profile" />
    </ProtectedRoute>
  ),
});

const contextsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/contexts",
  component: () => (
    <ProtectedRoute>
      <SettingsPage section="contexts" />
    </ProtectedRoute>
  ),
});

const friendsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/friends",
  component: () => (
    <ProtectedRoute>
      <FriendsPage />
    </ProtectedRoute>
  ),
});

const conversationsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/conversations",
  component: () => (
    <ProtectedRoute>
      <ConversationsPage />
    </ProtectedRoute>
  ),
});

const cashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash",
  component: () => (
    <ProtectedRoute>
      <CashTransactionsPage />
    </ProtectedRoute>
  ),
});

const cardTransactionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions",
  component: () => (
    <ProtectedRoute>
      <CardTransactionsPage />
    </ProtectedRoute>
  ),
});

const accountsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/accounts",
  component: () => (
    <ProtectedRoute>
      <CardsAccountsPage section="accounts" />
    </ProtectedRoute>
  ),
});

const cardsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards",
  component: () => (
    <ProtectedRoute>
      <CardsAccountsPage section="cards" />
    </ProtectedRoute>
  ),
});

const entitiesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/entities",
  component: () => (
    <ProtectedRoute>
      <EntitiesPage />
    </ProtectedRoute>
  ),
});

const budgetsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets",
  component: () => (
    <ProtectedRoute>
      <BudgetsPage />
    </ProtectedRoute>
  ),
});

const analysisRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/analysis",
  component: () => (
    <ProtectedRoute>
      <MonthlyAnalysisPage />
    </ProtectedRoute>
  ),
});

const exchangesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/exchanges",
  component: () => (
    <ProtectedRoute>
      <ExchangesPage />
    </ProtectedRoute>
  ),
});

const piggyBanksRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/piggy-banks",
  component: () => (
    <ProtectedRoute>
      <PiggyBanksPage />
    </ProtectedRoute>
  ),
});

const auditsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/audits",
  component: () => (
    <ProtectedRoute>
      <AuditsPage />
    </ProtectedRoute>
  ),
});

const categoriesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/categories",
  component: () => (
    <ProtectedRoute>
      <CategoriesPage />
    </ProtectedRoute>
  ),
});

const lineItemsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/line-items",
  component: () => (
    <ProtectedRoute>
      <LineItemsPage />
    </ProtectedRoute>
  ),
});

const subscriptionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/subscriptions",
  component: () => (
    <ProtectedRoute>
      <SubscriptionsPage />
    </ProtectedRoute>
  ),
});

const fiscalImportsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/fiscal-imports",
  component: () => (
    <ProtectedRoute>
      <FiscalImportsPage />
    </ProtectedRoute>
  ),
});

const donateRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/donate",
  component: DonateRouteComponent,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  loginRoute,
  healthcheckRoute,
  settingsRoute,
  contextsRoute,
  friendsRoute,
  conversationsRoute,
  cashRoute,
  cardTransactionsRoute,
  accountsRoute,
  cardsRoute,
  entitiesRoute,
  budgetsRoute,
  analysisRoute,
  exchangesRoute,
  piggyBanksRoute,
  auditsRoute,
  categoriesRoute,
  lineItemsRoute,
  subscriptionsRoute,
  fiscalImportsRoute,
  donateRoute,
]);

const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

export function App() {
  const [appQueryClient] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            retry: false,
            staleTime: 10_000,
          },
        },
      }),
  );
  const [appRouter] = useState(() => createRouter({ routeTree }));

  return (
    <QueryClientProvider client={appQueryClient}>
      <AuthProvider>
        <NotificationProvider>
          <RouterProvider router={appRouter} />
        </NotificationProvider>
      </AuthProvider>
    </QueryClientProvider>
  );
}
