import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useRouterState } from "@tanstack/react-router";
import {
  ArrowLeftRight,
  Building2,
  ClipboardCheck,
  CreditCard,
  HeartPulse,
  Lightbulb,
  MessageSquare,
  PieChart,
  PiggyBank,
  RefreshCw,
  Search,
  Smartphone,
  Tags,
  TrendingUp,
  User,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import {
  fetchCardTransaction,
  fetchDuePayments,
  listConversations,
  listFriendships,
  listUserCards,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

export type MainMenuKey = "data" | "card" | "cash" | "hub" | "profile";

interface SubTabItem {
  key: string;
  label: string;
  to: string;
  search?: Record<string, string | number>;
  icon: LucideIcon;
  notify?: boolean;
  active: boolean;
}

interface MainTabItem {
  key: MainMenuKey;
  label: string;
  to: string;
  search?: Record<string, string | number>;
  icon: LucideIcon;
  notify: boolean;
  active: boolean;
  subTabs: SubTabItem[];
}

function NotificationDot() {
  return (
    <span
      aria-label="unread notification"
      className="relative ml-1 inline-flex size-2.5 shrink-0 items-center justify-center"
    >
      <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-red-400 opacity-80" />
      <span className="relative inline-flex size-2 rounded-full bg-orange-500" />
    </span>
  );
}

function parseCardIdFromSearch(searchStr: string): number | null {
  try {
    const params = new URLSearchParams(searchStr);
    const raw = params.get("user_card_id");
    if (!raw) return null;
    const parsed = Number(raw);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
  } catch {
    return null;
  }
}

function parseCardTransactionIdFromPath(pathname: string): number | null {
  const match = pathname.match(/^\/card-transactions\/(\d+)(?:\/edit)?$/);
  if (!match) return null;
  const parsed = Number(match[1]);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

export function resolveActiveMainMenu(pathname: string): MainMenuKey {
  if (
    pathname.startsWith("/accounts") ||
    pathname.startsWith("/cards") ||
    pathname.startsWith("/categories") ||
    pathname.startsWith("/entities")
  ) {
    return "data";
  }
  if (pathname.startsWith("/card-transactions")) {
    return "card";
  }
  if (
    pathname.startsWith("/analysis") ||
    pathname.startsWith("/contexts") ||
    pathname.startsWith("/healthcheck") ||
    pathname.startsWith("/audits") ||
    pathname === "/"
  ) {
    return "hub";
  }
  if (
    pathname.startsWith("/settings") ||
    pathname.startsWith("/friends") ||
    pathname.startsWith("/conversations")
  ) {
    return "profile";
  }
  return "cash";
}

function normalizeSearchParams(raw: string): string {
  const params = new URLSearchParams(raw.startsWith("?") ? raw.slice(1) : raw);
  const sorted = [...params.entries()].sort(([a], [b]) => a.localeCompare(b));
  return new URLSearchParams(sorted).toString();
}

function searchRecordToString(search?: Record<string, string | number>): string {
  if (!search) return "";
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(search)) {
    params.set(key, String(value));
  }
  return normalizeSearchParams(params.toString());
}

export function AppTabs() {
  const queryClient = useQueryClient();
  const { isAuthenticated, me, locale } = useAuth();
  const t = getTranslations(locale);
  const location = useRouterState({ select: (s) => s.location });
  const pathname = location.pathname;
  const searchStr = typeof location.searchStr === "string" ? location.searchStr : "";
  const handleTabClick = (to: string, search?: Record<string, string | number>) => {
    if (pathname === to && normalizeSearchParams(searchStr) === searchRecordToString(search)) {
      void queryClient.invalidateQueries({ refetchType: "active" });
    }
  };
  const activeCardIdParam = parseCardIdFromSearch(searchStr);
  const activeCardTxId = parseCardTransactionIdFromPath(pathname);

  const cardTxDetailQuery = useQuery({
    queryKey: ["card_transaction", activeCardTxId],
    queryFn: () => fetchCardTransaction(activeCardTxId!),
    enabled: isAuthenticated && activeCardTxId !== null && activeCardIdParam === null,
  });

  const effectiveCardId =
    activeCardIdParam ?? cardTxDetailQuery.data?.transaction.user_card_id ?? null;

  const cardsQuery = useQuery({
    queryKey: ["user_cards"],
    queryFn: listUserCards,
    enabled: isAuthenticated,
  });

  const dueQuery = useQuery({
    queryKey: ["due-payments"],
    queryFn: fetchDuePayments,
    enabled: isAuthenticated,
  });

  const friendshipsQuery = useQuery({
    queryKey: ["friendships"],
    queryFn: listFriendships,
    enabled: isAuthenticated,
  });

  const unreadConvQuery = useQuery({
    queryKey: ["conversations", "unread"],
    queryFn: () => listConversations("unread"),
    enabled: isAuthenticated,
  });

  if (!isAuthenticated) {
    return null;
  }

  const activeMain = resolveActiveMainMenu(pathname);
  const rawCards = Array.isArray(cardsQuery.data) ? cardsQuery.data : [];
  const activeCards = rawCards.filter((c) => c.active);
  const hasDueToday = (dueQuery.data?.due_today_count ?? 0) > 0;
  const rawFriendships = Array.isArray(friendshipsQuery.data?.friendships)
    ? friendshipsQuery.data.friendships
    : [];
  const hasPendingFriendship = rawFriendships.some(
    (f) => f.state === "pending" && !f.is_requester,
  );
  const hasUnreadConversations = (unreadConvQuery.data?.total_unread ?? 0) > 0;

  const dataSubTabs: SubTabItem[] = [
    {
      key: "accounts",
      label: t.subAccounts,
      to: "/accounts",
      icon: Building2,
      active: pathname.startsWith("/accounts"),
    },
    {
      key: "cards",
      label: t.subCards,
      to: "/cards",
      icon: CreditCard,
      active: pathname.startsWith("/cards"),
    },
    {
      key: "categories",
      label: t.subCategories,
      to: "/categories",
      icon: Tags,
      active: pathname.startsWith("/categories"),
    },
    {
      key: "entities",
      label: t.subEntities,
      to: "/entities",
      icon: Users,
      active: pathname.startsWith("/entities"),
    },
  ];

  const cardSubTabs: SubTabItem[] =
    activeCards.length > 0
      ? [
          ...activeCards.map((card) => ({
            key: `card-${card.id}`,
            label: card.name,
            to: "/card-transactions",
            search: { user_card_id: card.id },
            icon: CreditCard,
            active:
              pathname.startsWith("/card-transactions") &&
              effectiveCardId === card.id,
          })),
          {
            key: "card-search",
            label: t.subSearch,
            to: "/card-transactions",
            icon: Search,
            active:
              pathname.startsWith("/card-transactions") &&
              effectiveCardId === null,
          },
        ]
      : [
          {
            key: "new-card",
            label: t.subNewCard,
            to: "/cards/new",
            icon: CreditCard,
            active: pathname.startsWith("/cards"),
          },
        ];

  const cashSubTabs: SubTabItem[] = [
    {
      key: "pix",
      label: t.subPix,
      to: "/cash",
      icon: Smartphone,
      notify: hasDueToday,
      active: pathname.startsWith("/cash"),
    },
    {
      key: "budget",
      label: t.subBudget,
      to: "/budgets",
      icon: PiggyBank,
      active: pathname.startsWith("/budgets"),
    },
    {
      key: "investment",
      label: t.subInvestment,
      to: "/piggy-banks",
      icon: TrendingUp,
      active: pathname.startsWith("/piggy-banks"),
    },
    {
      key: "subscription",
      label: t.subSubscription,
      to: "/subscriptions",
      icon: RefreshCw,
      active: pathname.startsWith("/subscriptions"),
    },
  ];

  const hubSubTabs: SubTabItem[] = [
    {
      key: "balance",
      label: t.subBalance,
      to: "/analysis",
      icon: PieChart,
      active: pathname.startsWith("/analysis"),
    },
    {
      key: "context",
      label: t.subContext,
      to: "/contexts",
      icon: ArrowLeftRight,
      active: pathname.startsWith("/contexts"),
    },
    ...(me?.user.admin
      ? [
          {
            key: "health-check",
            label: t.subHealthCheck,
            to: "/healthcheck",
            icon: HeartPulse,
            active: pathname.startsWith("/healthcheck") || pathname === "/",
          },
          {
            key: "audit",
            label: t.subAudit,
            to: "/audits",
            icon: ClipboardCheck,
            active: pathname.startsWith("/audits"),
          },
        ]
      : []),
  ];

  const profileSubTabs: SubTabItem[] = [
    {
      key: "me",
      label: t.subMe,
      to: "/settings",
      icon: User,
      active: pathname.startsWith("/settings"),
    },
    {
      key: "friendship",
      label: t.subFriendships,
      to: "/friends",
      icon: Users,
      notify: hasPendingFriendship,
      active: pathname.startsWith("/friends"),
    },
    {
      key: "conversation",
      label: t.subConversations,
      to: "/conversations",
      icon: MessageSquare,
      notify: hasUnreadConversations,
      active: pathname.startsWith("/conversations"),
    },
  ];

  const mainTabs: MainTabItem[] = [
    {
      key: "data",
      label: t.tabData,
      to: dataSubTabs[0].to,
      icon: Building2,
      notify: false,
      active: activeMain === "data",
      subTabs: dataSubTabs,
    },
    {
      key: "card",
      label: t.tabCard,
      to: cardSubTabs[0].to,
      search: cardSubTabs[0].search,
      icon: Wallet,
      notify: false,
      active: activeMain === "card",
      subTabs: cardSubTabs,
    },
    {
      key: "cash",
      label: t.tabCash,
      to: "/cash",
      icon: Smartphone,
      notify: hasDueToday,
      active: activeMain === "cash",
      subTabs: cashSubTabs,
    },
    {
      key: "hub",
      label: t.tabHub,
      to: "/analysis",
      icon: Lightbulb,
      notify: false,
      active: activeMain === "hub",
      subTabs: hubSubTabs,
    },
    {
      key: "profile",
      label: t.tabProfile,
      to: "/settings",
      icon: User,
      notify: hasPendingFriendship || hasUnreadConversations,
      active: activeMain === "profile",
      subTabs: profileSubTabs,
    },
  ];

  const currentMain = mainTabs.find((m) => m.active) ?? mainTabs[2];

  return (
    <div className="w-full max-w-[1420px]" id="tabs">
      {/* Row 1: 5 Main Tabs (compact stacked on mobile so all 5 fit without horizontal scroll) */}
      <ul
        role="tablist"
        aria-label="Main navigation"
        className="relative grid list-none grid-cols-5 gap-1 rounded-xl border border-slate-700/70 bg-slate-900/60 p-1 shadow-sm md:flex md:overflow-x-auto md:[scrollbar-width:none]"
      >
        {mainTabs.map((item) => {
          const Icon = item.icon;
          return (
            <li
              key={item.key}
              className="relative z-30 min-w-0 text-center md:flex-1 md:shrink-0"
            >
              <Link
                to={item.to}
                search={item.search}
                role="tab"
                aria-selected={item.active}
                onClick={() => handleTabClick(item.to, item.search)}
                className={`relative flex min-h-11 flex-col items-center justify-center gap-0.5 rounded-lg px-1 py-1.5 text-[10px] leading-tight font-semibold transition-all duration-200 md:min-h-8 md:flex-row md:gap-1.5 md:px-3 md:py-1 md:text-[13px] md:text-nowrap ${
                  item.active
                    ? "bg-sky-500 text-white shadow-sm shadow-sky-950/50"
                    : "text-slate-200 ring-1 ring-gray-800/80 hover:bg-slate-800/80"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span className="max-w-full truncate">{item.label}</span>
                {item.notify && (
                  <span className="absolute top-1 right-1 md:static md:ml-1">
                    <NotificationDot />
                  </span>
                )}
              </Link>
            </li>
          );
        })}
      </ul>

      {/* Row 2: Active Main Tab's Contextual Sub-Tabs */}
      <ul
        role="tablist"
        aria-label="Sub navigation"
        className={`mt-1 flex snap-x snap-mandatory list-none gap-1 overflow-x-auto rounded-xl border border-slate-700/60 bg-slate-900/45 p-1 [scrollbar-width:none] ${
          currentMain.subTabs.length <= 3 ? "[justify-content:safe_center]" : ""
        }`}
      >
        {currentMain.subTabs.map((sub) => {
          const Icon = sub.icon;
          return (
            <li
              key={sub.key}
              className={`snap-start text-center md:flex-1 ${
                currentMain.subTabs.length <= 3 ? "flex-1 shrink-0" : "shrink-0"
              }`}
            >
              <Link
                to={sub.to}
                search={sub.search}
                role="tab"
                aria-selected={sub.active}
                onClick={() => handleTabClick(sub.to, sub.search)}
                className={`flex min-h-9 items-center justify-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium text-nowrap transition-all duration-200 md:text-[13px] ${
                  sub.active
                    ? "bg-sky-500 text-white shadow-sm"
                    : "bg-slate-900/70 text-slate-300 ring-1 ring-slate-700/70 hover:bg-slate-800 hover:text-white"
                }`}
              >
                <Icon className="h-3.5 w-3.5 shrink-0" />
                <span>{sub.label}</span>
                {sub.notify && <NotificationDot />}
              </Link>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
