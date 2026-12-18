import { BankAccountsPage } from "@/routes/BankAccountsPage";
import { UserCardsPage } from "@/routes/UserCardsPage";

export function CardsAccountsPage({
  section = "all",
  view = "index",
  resourceId,
}: {
  section?: "all" | "accounts" | "cards";
  view?: "index" | "new" | "show" | "edit" | "references";
  resourceId?: number;
} = {}) {
  if (section === "accounts") {
    return (
      <BankAccountsPage
        view={view === "references" ? "index" : view}
        accountId={resourceId}
      />
    );
  }
  if (section === "cards") {
    return <UserCardsPage view={view} userCardId={resourceId} />;
  }
  if (view === "new") {
    return <UserCardsPage view="new" />;
  }
  return (
    <div className="w-full space-y-8">
      <BankAccountsPage view="index" />
      <UserCardsPage view="index" />
    </div>
  );
}
