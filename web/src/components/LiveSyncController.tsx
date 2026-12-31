import { useEffect } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { subscribeConversationStream } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";

export function LiveSyncController() {
  const { isAuthenticated } = useAuth();
  const queryClient = useQueryClient();

  useEffect(() => {
    if (!isAuthenticated) return;

    const controller = new AbortController();
    subscribeConversationStream((event) => {
      const { kind, conversation_public_id: convId } = event;

      if (kind === "cash_changed") {
        void queryClient.invalidateQueries({ queryKey: ["cash_installments"] });
        void queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
        void queryClient.invalidateQueries({ queryKey: ["due-payments"] });
        void queryClient.invalidateQueries({ queryKey: ["balances"] });
        return;
      }

      if (kind === "card_changed") {
        void queryClient.invalidateQueries({ queryKey: ["card_installments"] });
        void queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
        void queryClient.invalidateQueries({ queryKey: ["due-payments"] });
        void queryClient.invalidateQueries({ queryKey: ["balances"] });
        return;
      }

      void queryClient.invalidateQueries({ queryKey: ["conversations"] });
      if (convId) {
        void queryClient.invalidateQueries({ queryKey: ["conversation", convId] });
      }
      if (kind === "action_executed") {
        void queryClient.invalidateQueries({ queryKey: ["cash_installments"] });
        void queryClient.invalidateQueries({ queryKey: ["card_installments"] });
        void queryClient.invalidateQueries({ queryKey: ["due-payments"] });
      }
    }, controller.signal);

    return () => {
      controller.abort();
    };
  }, [isAuthenticated, queryClient]);

  return null;
}
