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
                  <Link to="/cash" className="hover:text-foreground">
                    {t.navCash}
                  </Link>
                  <Link to="/card-transactions" className="hover:text-foreground">
                    {t.navCardTx}
                  </Link>
                  <Link to="/cards" className="hover:text-foreground">
                    {t.navCards}
                  </Link>
                  <Link to="/budgets" className="hover:text-foreground">
                    {t.navBudgets}
                  </Link>
                  <Link to="/categories" className="hover:text-foreground">
                    {t.navCategories}
                  </Link>
                  <Link to="/line-items" className="hover:text-foreground">
                    {t.navLineItems}
                  </Link>
                  <Link to="/subscriptions" className="hover:text-foreground">
                    {t.navSubscriptions}
                  </Link>
                  <Link to="/fiscal-imports" className="hover:text-foreground">
                    {t.navFiscalImports}
                  </Link>
                  <Link to="/analysis" className="hover:text-foreground">
                    {t.navAnalysis}
                  </Link>
                  <Link to="/exchanges" className="hover:text-foreground">
                    {t.navExchanges}
                  </Link>
                  <Link to="/piggy-banks" className="hover:text-foreground">
                    {t.navPiggyBanks}
                  </Link>
                  <Link to="/audits" className="hover:text-foreground">
                    {t.navAudits}
                  </Link>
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
