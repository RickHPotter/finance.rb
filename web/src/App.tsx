import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  Link,
  Outlet,
  RouterProvider,
  createRootRoute,
  createRoute,
  createRouter,
  useNavigate,
  useRouterState,
} from "@tanstack/react-router";
import { AppShell } from "@/components/AppShell";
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

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: false,
      staleTime: 10_000,
    },
  },
});

function ShellLayout() {
  const { isAuthenticated, isLoading, locale } = useAuth();
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const t = getTranslations(locale);

  const isAuthScreen =
    pathname === "/login" || (!isLoading && !isAuthenticated && pathname !== "/");

  const navBar = (
    <nav className="flex max-w-full items-center gap-1.5 overflow-x-auto rounded-xl border border-slate-700/70 bg-slate-900/75 px-2 py-1.5 text-xs text-slate-200 shadow-sm backdrop-blur-xs">
      <Link
        to="/"
        className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white"
      >
        {t.navStatus}
      </Link>
      {isAuthenticated && (
        <>
          <Link to="/cash" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navCash}
          </Link>
          <Link to="/card-transactions" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navCardTx}
          </Link>
          <Link to="/cards" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navCards}
          </Link>
          <Link to="/budgets" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navBudgets}
          </Link>
          <Link to="/categories" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navCategories}
          </Link>
          <Link to="/line-items" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navLineItems}
          </Link>
          <Link to="/subscriptions" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navSubscriptions}
          </Link>
          <Link to="/fiscal-imports" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navFiscalImports}
          </Link>
          <Link to="/analysis" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navAnalysis}
          </Link>
          <Link to="/exchanges" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navExchanges}
          </Link>
          <Link to="/piggy-banks" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navPiggyBanks}
          </Link>
          <Link to="/audits" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navAudits}
          </Link>
          <Link to="/conversations" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navInbox}
          </Link>
          <Link to="/friends" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navFriends}
          </Link>
          <Link to="/settings" className="shrink-0 rounded-lg px-2.5 py-1 font-medium hover:bg-slate-800 hover:text-white">
            {t.navSettings}
          </Link>
        </>
      )}
    </nav>
  );

  return (
    <AppShell isAuthScreen={isAuthScreen} navSlot={navBar}>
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
  return (
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <NotificationProvider>
          <RouterProvider router={router} />
        </NotificationProvider>
      </AuthProvider>
    </QueryClientProvider>
  );
}
