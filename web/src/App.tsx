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
import { DesktopUpdateController } from "@/components/DesktopUpdateController";
import { DesktopZoomController } from "@/components/DesktopZoomController";
import { LiveSyncController } from "@/components/LiveSyncController";
import { RouteNavProvider } from "@/components/ScreenChrome";
import { AuthProvider, useAuth } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { AuditsPage } from "@/routes/AuditsPage";
import { BudgetsPage } from "@/routes/BudgetsPage";
import { CardTransactionsPage } from "@/routes/CardTransactionsPage";
import { CardsAccountsPage } from "@/routes/CardsAccountsPage";
import { CashTransactionsPage } from "@/routes/CashTransactionsPage";
import { CategoriesPage } from "@/routes/CategoriesPage";
import { ConversationsPage } from "@/routes/ConversationsPage";
import { DonationPage } from "@/routes/DonationPage";
import { EntitiesPage } from "@/routes/EntitiesPage";
import { ExchangesPage } from "@/routes/ExchangesPage";
import { FiscalImportsPage } from "@/routes/FiscalImportsPage";
import { FriendsPage } from "@/routes/FriendsPage";
import { LineItemsPage } from "@/routes/LineItemsPage";
import { LoginPage } from "@/routes/LoginPage";
import { MonthlyAnalysisPage } from "@/routes/MonthlyAnalysisPage";
import { PiggyBanksPage } from "@/routes/PiggyBanksPage";
import { SettingsPage } from "@/routes/SettingsPage";
import { SharedLedgerPage } from "@/routes/SharedLedgerPage";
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
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (s) => s.location.pathname });

  const isPublicSharedBook =
    pathname === "/lalas" ||
    pathname.startsWith("/lalas/") ||
    pathname.startsWith("/shared/") ||
    /^\/[^/]+\/external\/[^/]+/.test(pathname);
  const isSharedBookRoute = isPublicSharedBook || pathname.startsWith("/internal/");

  const isAuthScreen =
    pathname === "/login" ||
    (!isLoading &&
      !isAuthenticated &&
      pathname !== "/healthcheck" &&
      pathname !== "/donate" &&
      !isPublicSharedBook);

  return (
    <RouteNavProvider onNavigate={(to) => void navigate({ href: to })}>
      <AppShell
        isAuthScreen={isAuthScreen}
        navSlot={isAuthenticated && !isSharedBookRoute ? <AppTabs /> : undefined}
      >
        <DesktopZoomController />
        <DesktopUpdateController />
        <LiveSyncController />
        <Outlet />
      </AppShell>
    </RouteNavProvider>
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

const contextsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/contexts/new",
  component: () => (
    <ProtectedRoute>
      <SettingsPage section="contexts" view="new" />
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

function CashTransactionsRouteView() {
  const searchStr = useRouterState({
    select: (s) => (typeof s.location.searchStr === "string" ? s.location.searchStr : ""),
  });
  const accountKey = new URLSearchParams(searchStr).get("user_bank_account_id") ?? "all";
  return <CashTransactionsPage key={accountKey} urlSearch={searchStr} />;
}

const cashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash",
  component: () => (
    <ProtectedRoute>
      <CashTransactionsRouteView />
    </ProtectedRoute>
  ),
});

const cashNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash/new",
  component: () => (
    <ProtectedRoute>
      <CashTransactionsPage view="new" />
    </ProtectedRoute>
  ),
});

const cashShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash/$transactionId",
  component: () => {
    const { transactionId } = cashShowRoute.useParams();
    return (
      <ProtectedRoute>
        <CashTransactionsPage view="show" transactionId={Number(transactionId)} />
      </ProtectedRoute>
    );
  },
});

const cashEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cash/$transactionId/edit",
  component: () => {
    const { transactionId } = cashEditRoute.useParams();
    return (
      <ProtectedRoute>
        <CashTransactionsPage view="edit" transactionId={Number(transactionId)} />
      </ProtectedRoute>
    );
  },
});

function CardTransactionsRouteView() {
  const searchStr = useRouterState({
    select: (s) => (typeof s.location.searchStr === "string" ? s.location.searchStr : ""),
  });
  const cardKey = new URLSearchParams(searchStr).get("user_card_id") ?? "search";
  return <CardTransactionsPage key={cardKey} urlSearch={searchStr} />;
}

const cardTransactionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions",
  component: () => (
    <ProtectedRoute>
      <CardTransactionsRouteView />
    </ProtectedRoute>
  ),
});

const cardTransactionsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions/new",
  component: () => (
    <ProtectedRoute>
      <CardTransactionsPage view="new" />
    </ProtectedRoute>
  ),
});

const cardTransactionsShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions/$transactionId",
  component: () => {
    const { transactionId } = cardTransactionsShowRoute.useParams();
    return (
      <ProtectedRoute>
        <CardTransactionsPage view="show" transactionId={Number(transactionId)} />
      </ProtectedRoute>
    );
  },
});

const cardTransactionsEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/card-transactions/$transactionId/edit",
  component: () => {
    const { transactionId } = cardTransactionsEditRoute.useParams();
    return (
      <ProtectedRoute>
        <CardTransactionsPage view="edit" transactionId={Number(transactionId)} />
      </ProtectedRoute>
    );
  },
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

const accountsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/accounts/new",
  component: () => (
    <ProtectedRoute>
      <CardsAccountsPage section="accounts" view="new" />
    </ProtectedRoute>
  ),
});

const accountsShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/accounts/$accountId",
  component: () => {
    const { accountId } = accountsShowRoute.useParams();
    return (
      <ProtectedRoute>
        <CardsAccountsPage section="accounts" view="show" resourceId={Number(accountId)} />
      </ProtectedRoute>
    );
  },
});

const accountsEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/accounts/$accountId/edit",
  component: () => {
    const { accountId } = accountsEditRoute.useParams();
    return (
      <ProtectedRoute>
        <CardsAccountsPage section="accounts" view="edit" resourceId={Number(accountId)} />
      </ProtectedRoute>
    );
  },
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

const cardsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards/new",
  component: () => (
    <ProtectedRoute>
      <CardsAccountsPage section="cards" view="new" />
    </ProtectedRoute>
  ),
});

const cardsShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards/$cardId",
  component: () => {
    const { cardId } = cardsShowRoute.useParams();
    return (
      <ProtectedRoute>
        <CardsAccountsPage section="cards" view="show" resourceId={Number(cardId)} />
      </ProtectedRoute>
    );
  },
});

const cardsEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards/$cardId/edit",
  component: () => {
    const { cardId } = cardsEditRoute.useParams();
    return (
      <ProtectedRoute>
        <CardsAccountsPage section="cards" view="edit" resourceId={Number(cardId)} />
      </ProtectedRoute>
    );
  },
});

const cardsReferencesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/cards/$cardId/references",
  component: () => {
    const { cardId } = cardsReferencesRoute.useParams();
    return (
      <ProtectedRoute>
        <CardsAccountsPage section="cards" view="references" resourceId={Number(cardId)} />
      </ProtectedRoute>
    );
  },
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

const entitiesNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/entities/new",
  component: () => (
    <ProtectedRoute>
      <EntitiesPage view="new" />
    </ProtectedRoute>
  ),
});

const entitiesShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/entities/$entityId",
  component: () => {
    const { entityId } = entitiesShowRoute.useParams();
    return (
      <ProtectedRoute>
        <EntitiesPage view="show" entityId={Number(entityId)} />
      </ProtectedRoute>
    );
  },
});

const entitiesEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/entities/$entityId/edit",
  component: () => {
    const { entityId } = entitiesEditRoute.useParams();
    return (
      <ProtectedRoute>
        <EntitiesPage view="edit" entityId={Number(entityId)} />
      </ProtectedRoute>
    );
  },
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

const budgetsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets/new",
  component: () => (
    <ProtectedRoute>
      <BudgetsPage view="new" />
    </ProtectedRoute>
  ),
});

const budgetsShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets/$budgetId",
  component: () => {
    const { budgetId } = budgetsShowRoute.useParams();
    return (
      <ProtectedRoute>
        <BudgetsPage view="show" budgetId={Number(budgetId)} />
      </ProtectedRoute>
    );
  },
});

const budgetsEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets/$budgetId/edit",
  component: () => {
    const { budgetId } = budgetsEditRoute.useParams();
    return (
      <ProtectedRoute>
        <BudgetsPage view="edit" budgetId={Number(budgetId)} />
      </ProtectedRoute>
    );
  },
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

const exchangesNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/exchanges/new",
  component: () => (
    <ProtectedRoute>
      <ExchangesPage view="new" />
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

const piggyBanksNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/piggy-banks/new",
  component: () => (
    <ProtectedRoute>
      <PiggyBanksPage view="new" />
    </ProtectedRoute>
  ),
});

const piggyBanksShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/piggy-banks/$investmentId",
  component: () => {
    const { investmentId } = piggyBanksShowRoute.useParams();
    return (
      <ProtectedRoute>
        <PiggyBanksPage view="show" investmentId={Number(investmentId)} />
      </ProtectedRoute>
    );
  },
});

const piggyBanksEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/piggy-banks/$investmentId/edit",
  component: () => {
    const { investmentId } = piggyBanksEditRoute.useParams();
    return (
      <ProtectedRoute>
        <PiggyBanksPage view="edit" investmentId={Number(investmentId)} />
      </ProtectedRoute>
    );
  },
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

const categoriesNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/categories/new",
  component: () => (
    <ProtectedRoute>
      <CategoriesPage view="new" />
    </ProtectedRoute>
  ),
});

const categoriesShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/categories/$categoryId",
  component: () => {
    const { categoryId } = categoriesShowRoute.useParams();
    return (
      <ProtectedRoute>
        <CategoriesPage view="show" categoryId={Number(categoryId)} />
      </ProtectedRoute>
    );
  },
});

const categoriesEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/categories/$categoryId/edit",
  component: () => {
    const { categoryId } = categoriesEditRoute.useParams();
    return (
      <ProtectedRoute>
        <CategoriesPage view="edit" categoryId={Number(categoryId)} />
      </ProtectedRoute>
    );
  },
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

const lineItemsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/line-items/new",
  component: () => (
    <ProtectedRoute>
      <LineItemsPage view="new" />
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

const subscriptionsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/subscriptions/new",
  component: () => (
    <ProtectedRoute>
      <SubscriptionsPage view="new" />
    </ProtectedRoute>
  ),
});

const subscriptionsShowRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/subscriptions/$subscriptionId",
  component: () => {
    const { subscriptionId } = subscriptionsShowRoute.useParams();
    return (
      <ProtectedRoute>
        <SubscriptionsPage view="show" subscriptionId={Number(subscriptionId)} />
      </ProtectedRoute>
    );
  },
});

const subscriptionsEditRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/subscriptions/$subscriptionId/edit",
  component: () => {
    const { subscriptionId } = subscriptionsEditRoute.useParams();
    return (
      <ProtectedRoute>
        <SubscriptionsPage view="edit" subscriptionId={Number(subscriptionId)} />
      </ProtectedRoute>
    );
  },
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

const fiscalImportsNewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/fiscal-imports/new",
  component: () => (
    <ProtectedRoute>
      <FiscalImportsPage view="new" />
    </ProtectedRoute>
  ),
});

const donateRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/donate",
  component: DonationPage,
});

const lalasRootRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/lalas",
  component: () => <SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} initialKind="cash" />,
});

const lalasCashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/lalas/cash_transactions",
  component: () => <SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} initialKind="cash" />,
});

const lalasCashMonthRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/lalas/cash_transactions/month_year",
  component: () => <SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} initialKind="cash" />,
});

const lalasCardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/lalas/card_transactions",
  component: () => <SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} initialKind="card" />,
});

const lalasCardMonthRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/lalas/card_transactions/month_year",
  component: () => <SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} initialKind="card" />,
});

const sharedRootRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/shared/$shareToken",
  component: () => {
    const { shareToken } = sharedRootRoute.useParams();
    return <SharedLedgerPage source={{ mode: "shared", shareToken }} initialKind="cash" />;
  },
});

const sharedCashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/shared/$shareToken/cash_transactions",
  component: () => {
    const { shareToken } = sharedCashRoute.useParams();
    return <SharedLedgerPage source={{ mode: "shared", shareToken }} initialKind="cash" />;
  },
});

const sharedCardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/shared/$shareToken/card_transactions",
  component: () => {
    const { shareToken } = sharedCardRoute.useParams();
    return <SharedLedgerPage source={{ mode: "shared", shareToken }} initialKind="card" />;
  },
});

const internalRootRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/internal/$entityPublicId",
  component: () => {
    const { entityPublicId } = internalRootRoute.useParams();
    return (
      <ProtectedRoute>
        <SharedLedgerPage source={{ mode: "internal", entityPublicId }} initialKind="cash" />
      </ProtectedRoute>
    );
  },
});

const internalCashRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/internal/$entityPublicId/cash_transactions",
  component: () => {
    const { entityPublicId } = internalCashRoute.useParams();
    return (
      <ProtectedRoute>
        <SharedLedgerPage source={{ mode: "internal", entityPublicId }} initialKind="cash" />
      </ProtectedRoute>
    );
  },
});

const internalCardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/internal/$entityPublicId/card_transactions",
  component: () => {
    const { entityPublicId } = internalCardRoute.useParams();
    return (
      <ProtectedRoute>
        <SharedLedgerPage source={{ mode: "internal", entityPublicId }} initialKind="card" />
      </ProtectedRoute>
    );
  },
});

function LegacyExternalRouteView() {
  const searchStr = useRouterState({
    select: (s) => (typeof s.location.searchStr === "string" ? s.location.searchStr : ""),
  });
  const token = new URLSearchParams(searchStr).get("share_token");
  if (token) {
    return <Navigate to="/shared/$shareToken" params={{ shareToken: token }} replace />;
  }
  return <SharedLedgerPage source={{ mode: "shared", shareToken: "" }} initialKind="cash" />;
}

const legacyExternalRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/$userSlug/external/$entitySlug",
  component: LegacyExternalRouteView,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  loginRoute,
  healthcheckRoute,
  settingsRoute,
  contextsRoute,
  contextsNewRoute,
  friendsRoute,
  conversationsRoute,
  cashRoute,
  cashNewRoute,
  cashShowRoute,
  cashEditRoute,
  cardTransactionsRoute,
  cardTransactionsNewRoute,
  cardTransactionsShowRoute,
  cardTransactionsEditRoute,
  accountsRoute,
  accountsNewRoute,
  accountsShowRoute,
  accountsEditRoute,
  cardsRoute,
  cardsNewRoute,
  cardsShowRoute,
  cardsEditRoute,
  cardsReferencesRoute,
  entitiesRoute,
  entitiesNewRoute,
  entitiesShowRoute,
  entitiesEditRoute,
  budgetsRoute,
  budgetsNewRoute,
  budgetsShowRoute,
  budgetsEditRoute,
  analysisRoute,
  exchangesRoute,
  exchangesNewRoute,
  piggyBanksRoute,
  piggyBanksNewRoute,
  piggyBanksShowRoute,
  piggyBanksEditRoute,
  auditsRoute,
  categoriesRoute,
  categoriesNewRoute,
  categoriesShowRoute,
  categoriesEditRoute,
  lineItemsRoute,
  lineItemsNewRoute,
  subscriptionsRoute,
  subscriptionsNewRoute,
  subscriptionsShowRoute,
  subscriptionsEditRoute,
  fiscalImportsRoute,
  fiscalImportsNewRoute,
  donateRoute,
  lalasRootRoute,
  lalasCashRoute,
  lalasCashMonthRoute,
  lalasCardRoute,
  lalasCardMonthRoute,
  sharedRootRoute,
  sharedCashRoute,
  sharedCardRoute,
  internalRootRoute,
  internalCashRoute,
  internalCardRoute,
  legacyExternalRoute,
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
