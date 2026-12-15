import { useState } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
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

function ShellLayout() {
  const { isAuthenticated, isLoading } = useAuth();
  const pathname = useRouterState({ select: (s) => s.location.pathname });

  const isAuthScreen =
    pathname === "/login" || (!isLoading && !isAuthenticated && pathname !== "/");

  return (
    <AppShell
      isAuthScreen={isAuthScreen}
      navSlot={isAuthenticated ? <AppTabs /> : undefined}
    >
      <Outlet />
    </AppShell>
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

function CashRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <CashTransactionsPage /> : <LoginRouteComponent />;
}

function CardTransactionsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <CardTransactionsPage /> : <LoginRouteComponent />;
}

function CardsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <CardsAccountsPage /> : <LoginRouteComponent />;
}

function BudgetsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <BudgetsPage /> : <LoginRouteComponent />;
}

function AnalysisRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <MonthlyAnalysisPage /> : <LoginRouteComponent />;
}

function ExchangesRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <ExchangesPage /> : <LoginRouteComponent />;
}

function PiggyBanksRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <PiggyBanksPage /> : <LoginRouteComponent />;
}

function AuditsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <AuditsPage /> : <LoginRouteComponent />;
}

function CategoriesRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <CategoriesPage /> : <LoginRouteComponent />;
}

function LineItemsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <LineItemsPage /> : <LoginRouteComponent />;
}

function SubscriptionsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <SubscriptionsPage /> : <LoginRouteComponent />;
}

function FiscalImportsRouteComponent() {
  const { isAuthenticated, isLoading } = useAuth();
  if (isLoading) {
    return null;
  }
  return isAuthenticated ? <FiscalImportsPage /> : <LoginRouteComponent />;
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

const cashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash",
  component: CashRouteComponent,
});

const cardTransactionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions",
  component: CardTransactionsRouteComponent,
});

const cardsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards",
  component: CardsRouteComponent,
});

const budgetsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets",
  component: BudgetsRouteComponent,
});

const analysisRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/analysis",
  component: AnalysisRouteComponent,
});

const exchangesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/exchanges",
  component: ExchangesRouteComponent,
});

const piggyBanksRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/piggy-banks",
  component: PiggyBanksRouteComponent,
});

const auditsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/audits",
  component: AuditsRouteComponent,
});

const categoriesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/categories",
  component: CategoriesRouteComponent,
});

const lineItemsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/line-items",
  component: LineItemsRouteComponent,
});

const subscriptionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/subscriptions",
  component: SubscriptionsRouteComponent,
});

const fiscalImportsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/fiscal-imports",
  component: FiscalImportsRouteComponent,
});

const donateRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/donate",
  component: DonateRouteComponent,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  loginRoute,
  settingsRoute,
  friendsRoute,
  conversationsRoute,
  cashRoute,
  cardTransactionsRoute,
  cardsRoute,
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
