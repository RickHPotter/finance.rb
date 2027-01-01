import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LiveSyncController } from "@/components/LiveSyncController";
import type { ConversationStreamEvent } from "@/lib/api";

let streamHandler: ((event: ConversationStreamEvent) => void) | null = null;
const unsubscribeAbort = vi.fn();

vi.mock("@/lib/auth-context", () => ({
  useAuth: () => ({ isAuthenticated: true }),
}));

vi.mock("@/lib/api", async () => {
  const actual = await vi.importActual<typeof import("@/lib/api")>("@/lib/api");
  return {
    ...actual,
    subscribeConversationStream: (
      onEvent: (event: ConversationStreamEvent) => void,
      signal: AbortSignal,
    ) => {
      streamHandler = onEvent;
      signal.addEventListener("abort", unsubscribeAbort);
    },
  };
});

describe("LiveSyncController", () => {
  afterEach(() => {
    cleanup();
    streamHandler = null;
    unsubscribeAbort.mockClear();
  });

  it("invalidates targeted query keys for cash, card, and conversation events", () => {
    const client = new QueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");

    const { unmount } = render(
      <QueryClientProvider client={client}>
        <LiveSyncController />
      </QueryClientProvider>,
    );

    expect(streamHandler).not.toBeNull();

    streamHandler!({ conversation_public_id: "", kind: "cash_changed" });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["cash_installments"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["cash_transactions"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["due-payments"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["balances"] });

    spy.mockClear();
    streamHandler!({ conversation_public_id: "", kind: "card_changed" });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["card_installments"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["card_transactions"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["due-payments"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["balances"] });

    spy.mockClear();
    streamHandler!({ conversation_public_id: "conv-1", kind: "message_created" });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["conversations"] });
    expect(spy).toHaveBeenCalledWith({ queryKey: ["conversation", "conv-1"] });

    unmount();
    expect(unsubscribeAbort).toHaveBeenCalledTimes(1);
  });
});
