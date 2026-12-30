import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Bot, ExternalLink, MessageSquare } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { EntityAvatar } from "@/components/EntityAvatar";
import { useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  ApiClientError,
  executeMessageActionApi,
  fetchConversation,
  listConversations,
  listFriendships,
  resolveConversationApi,
  sendMessageApi,
  setConversationFlagApi,
  subscribeConversationStream,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import {
  formatMessagePreview,
  formatNotificationDate,
  formatNotificationMoney,
  parseNotificationPayload,
} from "@/lib/message-format";
import { useNotifications } from "@/lib/notifications";
import type { MessageActionKind } from "@/types/generated/MessageActionKind";
import type { MessageDto } from "@/types/generated/MessageDto";

type ReadFilter = "active" | "unread";
type ConversationKindFilter = "human" | "assistant";
type AssistantMessageFilter = "all" | "pending";
type MessageSide = "theirs" | "mine";

export function ConversationsPage() {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { locale, me } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const isPt = locale === "pt-BR";

  const [readFilter, setReadFilter] = useState<ReadFilter>("active");
  const [selectedKinds, setSelectedKinds] = useState<ConversationKindFilter[]>([
    "human",
    "assistant",
  ]);
  const [showArchived, setShowArchived] = useState(false);
  const [showMuted, setShowMuted] = useState(false);
  const [selectedPublicId, setSelectedPublicId] = useState<string | null>(null);
  const [draftBody, setDraftBody] = useState("");
  const [messageFilter, setMessageFilter] = useState<AssistantMessageFilter>("pending");
  const [messageSides, setMessageSides] = useState<MessageSide[]>(["theirs", "mine"]);
  const messagesScrollRef = useRef<HTMLDivElement | null>(null);
  const selectedPublicIdRef = useRef<string | null>(selectedPublicId);
  selectedPublicIdRef.current = selectedPublicId;

  useEffect(() => {
    const controller = new AbortController();
    subscribeConversationStream((event) => {
      void queryClient.invalidateQueries({ queryKey: ["conversations"] });
      if (selectedPublicIdRef.current === event.conversation_public_id) {
        void queryClient.invalidateQueries({
          queryKey: ["conversation", event.conversation_public_id],
        });
      }
    }, controller.signal);
    return () => {
      controller.abort();
    };
  }, [queryClient]);

  const queryFilter = showArchived ? "archived" : "active";
  const listQuery = useQuery({
    queryKey: ["conversations", queryFilter],
    queryFn: () => listConversations(queryFilter),
  });

  const friendshipsQuery = useQuery({
    queryKey: ["friendships"],
    queryFn: listFriendships,
  });

  const detailQuery = useQuery({
    queryKey: ["conversation", selectedPublicId],
    queryFn: () => fetchConversation(selectedPublicId!),
    enabled: Boolean(selectedPublicId),
  });

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    notifyError(msg);
  };

  const sendMutation = useMutation({
    mutationFn: (body: string) => sendMessageApi(selectedPublicId!, { body }),
    onSuccess: async () => {
      setDraftBody("");
      await queryClient.invalidateQueries({ queryKey: ["conversation", selectedPublicId] });
      await queryClient.invalidateQueries({ queryKey: ["conversations"] });
    },
    onError: handleApiError,
  });

  const resolveMutation = useMutation({
    mutationFn: (friendshipPublicId: string) =>
      resolveConversationApi({ friendship_public_id: friendshipPublicId }),
    onSuccess: async (conv) => {
      setSelectedPublicId(conv.public_id);
      await queryClient.invalidateQueries({ queryKey: ["conversations"] });
    },
    onError: handleApiError,
  });

  const actionMutation = useMutation({
    mutationFn: ({ messageId, action }: { messageId: number; action: MessageActionKind }) =>
      executeMessageActionApi(selectedPublicId!, messageId, { action }),
    onSuccess: async (outcome) => {
      const actionSuccessLabel =
        outcome.action === "apply"
          ? isPt
            ? "Alteração aplicada com sucesso."
            : "Transaction action applied."
          : outcome.action === "revert"
            ? isPt
              ? "Alteração revertida."
              : "Action reverted."
            : outcome.action === "reject"
              ? isPt
                ? "Notificação rejeitada."
                : "Notification rejected."
              : isPt
                ? "Notificação confirmada."
                : "Notification acknowledged.";
      notifySuccess(actionSuccessLabel);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["conversation", selectedPublicId] }),
        queryClient.invalidateQueries({ queryKey: ["conversations"] }),
        queryClient.invalidateQueries({ queryKey: ["cash-transactions"] }),
        queryClient.invalidateQueries({ queryKey: ["balances"] }),
      ]);
    },
    onError: handleApiError,
  });

  const handleSend = (event: FormEvent) => {
    event.preventDefault();
    if (selectedPublicId && draftBody.trim()) {
      sendMutation.mutate(draftBody.trim());
    }
  };

  const toggleSide = (side: MessageSide) => {
    setMessageSides((prev) => {
      if (prev.includes(side)) {
        const next = prev.filter((s) => s !== side);
        return next.length > 0 ? next : [side];
      }
      return [...prev, side];
    });
  };

  const toggleKind = (kind: ConversationKindFilter) => {
    setSelectedKinds((prev) => {
      if (prev.includes(kind)) {
        const next = prev.filter((k) => k !== kind);
        return next.length > 0 ? next : [kind];
      }
      return [...prev, kind];
    });
  };

  const acceptedFriends =
    friendshipsQuery.data?.friendships.filter((f) => f.state === "accepted") ?? [];

  const filteredConversations = (listQuery.data?.conversations ?? []).filter((conv) => {
    if (readFilter === "unread" && conv.unread_count <= 0) return false;
    const convKind: ConversationKindFilter =
      conv.kind === "assistant" ? "assistant" : "human";
    if (!selectedKinds.includes(convKind)) return false;
    if (showMuted && !conv.muted_at) return false;
    return true;
  });

  const formatConvTitle = (kind: string, counterpart: string) =>
    kind === "assistant"
      ? `${isPt ? "Assistente" : "Assistant"} · ${counterpart}`
      : counterpart;

  const activeConversation = detailQuery.data?.conversation;
  const isAssistantConv = activeConversation?.kind === "assistant";
  const allMessages = detailQuery.data?.messages ?? [];
  const isPendingAttention = (m: MessageDto) =>
    m.action_state === "pending" ||
    m.action_state === "failed" ||
    (m.action_state === "accepted" && m.auto_applied && !m.acknowledged);
  const pendingCount = allMessages.filter(isPendingAttention).length;

  const visibleMessages = isAssistantConv
    ? allMessages.filter((msg) => {
        const isMine = msg.user_id === me?.user.id;
        const side: MessageSide = isMine ? "mine" : "theirs";
        if (!messageSides.includes(side)) return false;
        if (messageFilter === "pending") {
          return isPendingAttention(msg);
        }
        return true;
      })
    : allMessages;

  useEffect(() => {
    const el = messagesScrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [selectedPublicId, visibleMessages.length, messageFilter, messageSides]);

  return (
    <div className="grid w-full gap-3 md:grid-cols-[17.5rem_minmax(0,1fr)] md:gap-6">
      <Card>
        <CardHeader className="space-y-3">
          <div className="flex items-center justify-between">
            <CardTitle>{t.inboxTitle}</CardTitle>
            {listQuery.data && listQuery.data.total_unread > 0 && (
              <Badge>{listQuery.data.total_unread}</Badge>
            )}
          </div>
          <div className="space-y-1.5">
            <div className="grid grid-cols-2 gap-1.5">
              <Button
                size="sm"
                variant={readFilter === "active" ? "default" : "outline"}
                onClick={() => setReadFilter("active")}
              >
                {t.filterActive}
              </Button>
              <Button
                size="sm"
                variant={readFilter === "unread" ? "default" : "outline"}
                className={
                  readFilter === "unread"
                    ? "border-rose-600 bg-rose-600 text-white hover:bg-rose-700"
                    : undefined
                }
                onClick={() => setReadFilter("unread")}
              >
                {t.filterUnread}
              </Button>
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              <Button
                size="sm"
                variant={selectedKinds.includes("human") ? "default" : "outline"}
                onClick={() => toggleKind("human")}
              >
                {isPt ? "Humano" : "Human"}
              </Button>
              <Button
                size="sm"
                variant={selectedKinds.includes("assistant") ? "default" : "outline"}
                className={
                  selectedKinds.includes("assistant")
                    ? "border-amber-500 bg-amber-500 text-stone-950 hover:bg-amber-600 dark:border-amber-400"
                    : undefined
                }
                onClick={() => toggleKind("assistant")}
              >
                {isPt ? "Assistente" : "Assistant"}
              </Button>
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              <Button
                size="sm"
                variant={showArchived ? "default" : "outline"}
                className={
                  showArchived
                    ? "border-sky-600 bg-sky-600 text-white hover:bg-sky-700"
                    : undefined
                }
                onClick={() => setShowArchived((prev) => !prev)}
              >
                {t.filterArchived}
              </Button>
              <Button
                size="sm"
                variant={showMuted ? "default" : "outline"}
                className={
                  showMuted
                    ? "border-violet-600 bg-violet-600 text-white hover:bg-violet-700"
                    : undefined
                }
                onClick={() => setShowMuted((prev) => !prev)}
              >
                {t.filterMuted}
              </Button>
            </div>
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          {acceptedFriends.length > 0 && (
            <div className="space-y-1.5">
              <div className="text-xs font-medium text-muted-foreground">
                {t.startChatPrompt}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {acceptedFriends.map((f) => (
                  <Button
                    key={f.public_id}
                    variant="secondary"
                    size="sm"
                    onClick={() => resolveMutation.mutate(f.public_id)}
                  >
                    {f.counterpart.display_name ?? f.counterpart.email}
                  </Button>
                ))}
              </div>
            </div>
          )}

          <ul className="divide-y divide-border rounded-md border border-border">
            {filteredConversations.length === 0 && (
              <li className="p-3 text-xs text-muted-foreground">{t.noConversations}</li>
            )}
            {filteredConversations.map((conv) => {
              const isAssistant = conv.kind === "assistant";
              const isSelected = selectedPublicId === conv.public_id;
              const counterpart = conv.counterpart_display_name ?? conv.counterpart_email;
              const preview = formatMessagePreview(
                conv.last_message_kind,
                conv.last_message_body,
                conv.last_message_headers,
                locale,
              );
              return (
                <li key={conv.public_id}>
                  <button
                    type="button"
                    onClick={() => {
                      setSelectedPublicId(conv.public_id);
                      setMessageFilter("pending");
                      setMessageSides(["theirs", "mine"]);
                    }}
                    className={`flex w-full items-start justify-between gap-2 p-3 text-left text-sm transition ${
                      isAssistant
                        ? "bg-amber-50/60 hover:bg-amber-100/70 dark:bg-amber-950/20 dark:hover:bg-amber-950/40"
                        : "hover:bg-secondary/60"
                    } ${isSelected ? "ring-1 ring-inset ring-primary/60" : ""}`}
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <EntityAvatar
                        name={counterpart}
                        avatarName={
                          isAssistant
                            ? "people/21.png"
                            : (conv.counterpart_avatar_name ?? "people/0.png")
                        }
                        avatarAttachmentId={isAssistant ? null : conv.counterpart_avatar_attachment_id}
                        sizeClass="size-10"
                        iconClass="h-5 w-5"
                        className={`ring-2 ${
                          isAssistant
                            ? "ring-amber-200 dark:ring-amber-500/40"
                            : "ring-border"
                        }`}
                      />
                      <div className="min-w-0 space-y-0.5">
                        <div className="flex items-center gap-1.5">
                          {isAssistant ? (
                            <Bot className="size-3.5 shrink-0 text-amber-600 dark:text-amber-400" />
                          ) : (
                            <MessageSquare className="size-3.5 shrink-0 text-muted-foreground" />
                          )}
                          <span className="truncate font-medium">
                            {formatConvTitle(conv.kind, counterpart)}
                          </span>
                        </div>
                        {preview && (
                          <div className="truncate text-xs text-muted-foreground">{preview}</div>
                        )}
                      </div>
                    </div>
                    {conv.unread_count > 0 && <Badge>{conv.unread_count}</Badge>}
                  </button>
                </li>
              );
            })}
          </ul>
        </CardContent>
      </Card>

      <Card className="flex h-[70dvh] min-h-[24rem] flex-col md:h-[calc(100svh-14rem)] md:min-h-[36rem]">
        <CardHeader className="flex shrink-0 flex-col gap-3 space-y-0 sm:flex-row sm:items-start sm:justify-between">
          <div className="space-y-1">
            <CardTitle className="flex items-center gap-2">
              {activeConversation ? (
                <div className="flex items-center gap-3">
                  <EntityAvatar
                    name={
                      activeConversation.counterpart_display_name ??
                      activeConversation.counterpart_email
                    }
                    avatarName={
                      isAssistantConv
                        ? "people/21.png"
                        : (activeConversation.counterpart_avatar_name ?? "people/0.png")
                    }
                    avatarAttachmentId={
                      isAssistantConv ? null : activeConversation.counterpart_avatar_attachment_id
                    }
                    sizeClass="size-11"
                    iconClass="h-5 w-5"
                    className={`ring-2 ${
                      isAssistantConv
                        ? "ring-amber-200 dark:ring-amber-500/40"
                        : "ring-border"
                    }`}
                  />
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <span className="truncate">
                      {formatConvTitle(
                        activeConversation.kind,
                        activeConversation.counterpart_display_name ??
                          activeConversation.counterpart_email,
                      )}
                    </span>
                    <Badge
                      variant={isAssistantConv ? "secondary" : "outline"}
                      className="text-[10px]"
                    >
                      {isAssistantConv
                        ? isPt
                          ? "Assistente"
                          : "Assistant"
                        : isPt
                          ? "Chat"
                          : "Human"}
                    </Badge>
                  </div>
                </div>
              ) : (
                t.inboxTitle
              )}
            </CardTitle>
            {isAssistantConv && (
              <div className="flex flex-wrap items-center gap-1.5 pt-1">
                <Button
                  size="sm"
                  variant={messageFilter === "pending" ? "default" : "outline"}
                  onClick={() => setMessageFilter("pending")}
                >
                  {isPt ? `Pendentes (${pendingCount})` : `Pending (${pendingCount})`}
                </Button>
                <Button
                  size="sm"
                  variant={messageFilter === "all" ? "default" : "outline"}
                  onClick={() => setMessageFilter("all")}
                >
                  {isPt ? "Todas" : "All"}
                </Button>
                <span className="px-1 text-xs text-muted-foreground">|</span>
                <Button
                  size="sm"
                  variant={messageSides.includes("theirs") ? "default" : "outline"}
                  className={
                    messageSides.includes("theirs")
                      ? "border-amber-600 bg-amber-500 text-stone-950 hover:bg-amber-600"
                      : undefined
                  }
                  onClick={() => toggleSide("theirs")}
                >
                  {isPt ? "Deles" : "Theirs"}
                </Button>
                <Button
                  size="sm"
                  variant={messageSides.includes("mine") ? "default" : "outline"}
                  className={
                    messageSides.includes("mine")
                      ? "border-emerald-600 bg-emerald-600 text-white hover:bg-emerald-700"
                      : undefined
                  }
                  onClick={() => toggleSide("mine")}
                >
                  {isPt ? "Minhas" : "Mine"}
                </Button>
              </div>
            )}
          </div>
          {activeConversation && (
            <div className="flex shrink-0 gap-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  const action = activeConversation.archived_at ? "unarchive" : "archive";
                  void setConversationFlagApi(activeConversation.public_id, action).then(() => {
                    void queryClient.invalidateQueries({ queryKey: ["conversations"] });
                    void queryClient.invalidateQueries({
                      queryKey: ["conversation", selectedPublicId],
                    });
                  });
                }}
              >
                {activeConversation.archived_at ? t.unarchiveChat : t.archiveChat}
              </Button>
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  const action = activeConversation.muted_at ? "unmute" : "mute";
                  void setConversationFlagApi(activeConversation.public_id, action).then(() => {
                    void queryClient.invalidateQueries({ queryKey: ["conversations"] });
                    void queryClient.invalidateQueries({
                      queryKey: ["conversation", selectedPublicId],
                    });
                  });
                }}
              >
                {activeConversation.muted_at ? t.unmuteChat : t.muteChat}
              </Button>
            </div>
          )}
        </CardHeader>
        <CardContent className="flex min-h-0 flex-1 flex-col gap-4">
          {detailQuery.data ? (
            <>
              <div
                ref={messagesScrollRef}
                className="min-h-0 flex-1 space-y-3 overflow-y-auto rounded-md border border-border p-3"
              >
                {visibleMessages.length === 0 ? (
                  <p className="py-8 text-center text-xs text-muted-foreground">
                    {isPt ? "Nenhuma mensagem neste filtro." : "No messages match this filter."}
                  </p>
                ) : (
                  visibleMessages.map((msg) => (
                    <MessageBubble
                      key={msg.id}
                      msg={msg}
                      isMine={msg.user_id === me?.user.id}
                      locale={locale}
                      isPendingAction={actionMutation.isPending}
                      onAction={(action) => actionMutation.mutate({ messageId: msg.id, action })}
                      onNavigate={(path) => navigate(path)}
                    />
                  ))
                )}
              </div>

              {isAssistantConv ? (
                <div className="shrink-0 rounded-md border border-amber-200 bg-amber-50/70 px-3 py-2 text-xs text-amber-900 dark:border-amber-500/30 dark:bg-amber-950/30 dark:text-amber-200">
                  {isPt
                    ? "Feed do assistente é somente leitura — use os botões de ação nas mensagens acima."
                    : "Assistant feed is read-only — use the action buttons on the messages above."}
                </div>
              ) : (
                <form className="flex shrink-0 gap-2" onSubmit={handleSend}>
                  <Input
                    placeholder={t.messagePlaceholder}
                    value={draftBody}
                    onChange={(e) => setDraftBody(e.target.value)}
                  />
                  <Button type="submit" disabled={sendMutation.isPending}>
                    {t.sendMessage}
                  </Button>
                </form>
              )}
            </>
          ) : (
            <div className="flex flex-1 items-center justify-center">
              <p className="text-sm text-muted-foreground">{t.noConversations}</p>
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}

function MessageBubble({
  msg,
  isMine,
  locale,
  isPendingAction,
  onAction,
  onNavigate,
}: {
  msg: MessageDto;
  isMine: boolean;
  locale: "en" | "pt-BR";
  isPendingAction: boolean;
  onAction: (action: MessageActionKind) => void;
  onNavigate: (path: string) => void;
}) {
  const isPt = locale === "pt-BR";
  const isActionable = msg.kind !== "human";
  const parsed = isActionable ? parseNotificationPayload(msg.headers) : null;

  const stateBadgeLabel = (): { label: string; className: string } | null => {
    switch (msg.action_state) {
      case "pending":
        return {
          label: isPt ? "Pendente" : "Pending",
          className:
            "border-amber-300 bg-amber-100 text-amber-900 dark:border-amber-500/40 dark:bg-amber-950/60 dark:text-amber-200",
        };
      case "accepted": {
        const text =
          msg.kind === "paid_state_sync"
            ? isPt
              ? "Confirmado"
              : "Acknowledged"
            : parsed?.action === "destroy"
              ? isPt
                ? "Já excluída"
                : "Already deleted"
              : parsed?.action === "update"
                ? isPt
                  ? "Já atualizada"
                  : "Already updated"
                : isPt
                  ? "Já criada"
                  : "Already created";
        return {
          label: text,
          className:
            "border-emerald-300 bg-emerald-100 text-emerald-900 dark:border-emerald-500/40 dark:bg-emerald-950/60 dark:text-emerald-200",
        };
      }
      case "rejected":
        return {
          label: isPt ? "Rejeitada" : "Rejected",
          className:
            "border-rose-300 bg-rose-100 text-rose-900 dark:border-rose-500/40 dark:bg-rose-950/60 dark:text-rose-200",
        };
      case "reverted":
        return {
          label: isPt ? "Revertida" : "Reverted",
          className:
            "border-rose-300 bg-rose-100 text-rose-900 dark:border-rose-500/40 dark:bg-rose-950/60 dark:text-rose-200",
        };
      case "expired":
        return {
          label: isPt ? "Desatualizada" : "Outdated",
          className: "border-border bg-secondary text-muted-foreground",
        };
      case "failed":
        return {
          label: isPt ? "Falhou" : "Failed",
          className:
            "border-rose-400 bg-rose-100 text-rose-900 dark:border-rose-500/50 dark:bg-rose-950/70 dark:text-rose-200",
        };
      case "unavailable":
        return {
          label: isPt ? "Indisponível" : "Unavailable",
          className: "border-border bg-secondary text-muted-foreground",
        };
      default:
        return null;
    }
  };

  const presenterLabel = isActionable
    ? isMine
      ? isPt
        ? "Seu assistente"
        : "Your assistant"
      : isPt
        ? `Assistente de ${msg.author_display_name ?? msg.author_email}`
        : `Assistant of ${msg.author_display_name ?? msg.author_email}`
    : msg.author_display_name ?? msg.author_email;

  const badge = stateBadgeLabel();
  const canRecipientAct =
    isActionable &&
    !isMine &&
    (msg.action_state === "pending" || msg.action_state === "failed");
  const canRecipientRevert =
    isActionable &&
    !isMine &&
    msg.action_state === "accepted" &&
    msg.kind !== "paid_state_sync";

  const senderTxPath =
    isMine &&
    msg.reference_transactable_id &&
    msg.kind !== "transaction_destroy_notification"
      ? msg.reference_transactable_type === "CardTransaction"
        ? `/card-transactions/${msg.reference_transactable_id}/edit`
        : msg.reference_transactable_type === "CashTransaction"
          ? `/cash-transactions/${msg.reference_transactable_id}/edit`
          : null
      : null;

  return (
    <div className={`flex items-end gap-2.5 ${isMine ? "justify-end" : "justify-start"}`}>
      {isActionable && (
        <img
          src="/avatars/people/21.png"
          alt={presenterLabel}
          className={`size-9 shrink-0 self-end rounded-full bg-white object-cover ring-2 ring-amber-200 ${
            isMine ? "order-last" : ""
          }`}
        />
      )}
      <div
        className={`flex-1 rounded-xl border p-3 text-sm ${
          isMine ? "ml-8 bg-secondary/70 border-border" : "mr-8 bg-background border-border"
        } ${isActionable ? "ring-1 ring-amber-500/20" : ""}`}
      >
      <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span className="font-semibold">
          {presenterLabel}
          {isActionable ? ` · #${msg.id}` : ""}
        </span>
        <div className="flex flex-wrap items-center gap-1.5">
          {msg.auto_applied && (
            <Badge variant="outline" className="text-[10px]">
              {isPt ? "Auto-aplicada" : "Auto-applied"}
            </Badge>
          )}
          {badge && (
            <span
              className={`inline-flex items-center rounded-full border px-2 py-0.5 text-[10px] font-semibold uppercase ${badge.className}`}
            >
              {badge.label}
            </span>
          )}
        </div>
      </div>

      {parsed ? (
        <div className="space-y-2 text-sm">
          {parsed.receiverFirstName && (
            <p className="font-semibold">
              {isPt ? `Olá, ${parsed.receiverFirstName}!` : `Hello, ${parsed.receiverFirstName}!`}
            </p>
          )}
          <p className="text-muted-foreground">
            {parsed.version === "message_paid_state_v1"
              ? parsed.action === "paid"
                ? isPt
                  ? "Paguei a transação compartilhada."
                  : "I paid your shared transaction."
                : isPt
                  ? "Desmarquei o pagamento da transação compartilhada."
                  : "I marked your shared transaction as unpaid."
              : parsed.action === "destroy"
                ? isPt
                  ? "Excluí uma transação em seu nome."
                  : "I deleted a transaction involving you."
                : parsed.action === "update"
                  ? isPt
                    ? "Atualizei uma transação envolvendo você."
                    : "I updated a transaction involving you."
                  : isPt
                    ? "Criei uma transação envolvendo você."
                    : "I created a transaction involving you."}
          </p>
          <div className="rounded-lg border border-border bg-secondary/40 p-2.5 text-xs space-y-1">
            {parsed.transactionLabel && (
              <div className="font-bold uppercase tracking-wide text-foreground">
                {parsed.transactionLabel}
              </div>
            )}
            {parsed.description && (
              <div>
                <span className="text-muted-foreground">
                  {isPt ? "Descrição: " : "Description: "}
                </span>
                <span className="font-medium text-foreground">{parsed.description}</span>
              </div>
            )}
            {parsed.date && (
              <div>
                <span className="text-muted-foreground">{isPt ? "Data: " : "Date: "}</span>
                <span>{formatNotificationDate(parsed.date, locale)}</span>
              </div>
            )}
            {parsed.referenceMonthYear && (
              <div>
                <span className="text-muted-foreground">
                  {isPt ? "Referência: " : "Reference: "}
                </span>
                <span>{parsed.referenceMonthYear}</span>
              </div>
            )}
            {parsed.price !== null && (
              <div>
                <span className="text-muted-foreground">{isPt ? "Valor: " : "Amount: "}</span>
                <span className="font-mono font-semibold tabular-nums">
                  {formatNotificationMoney(parsed.price)}
                </span>
              </div>
            )}
            {parsed.installmentNumber !== null && (
              <div>
                <span className="text-muted-foreground">{isPt ? "Parcela: " : "Installment: "}</span>
                <span>#{parsed.installmentNumber}</span>
              </div>
            )}
            {parsed.installments.length > 0 && (
              <div className="pt-1">
                <div className="font-semibold text-muted-foreground">
                  {isPt ? "Parcelas" : "Installments"} (
                  {parsed.installmentsCount ?? parsed.installments.length})
                </div>
                <ul className="mt-1 space-y-0.5">
                  {parsed.installments.map((inst) => (
                    <li
                      key={`${inst.number}-${inst.date ?? ""}`}
                      className="flex items-center justify-between gap-2 font-mono text-[11px]"
                    >
                      <span>
                        #{inst.number} · {formatNotificationDate(inst.date, locale)}
                      </span>
                      <span className="tabular-nums">{formatNotificationMoney(inst.price)}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        </div>
      ) : (
        <p className="whitespace-pre-wrap">{msg.body}</p>
      )}

      {canRecipientAct && (
        <div className="mt-3 flex flex-wrap gap-2">
          {msg.kind === "paid_state_sync" ? (
            <Button
              size="sm"
              className="bg-emerald-600 text-white hover:bg-emerald-700"
              disabled={isPendingAction}
              onClick={() => onAction("acknowledge")}
            >
              OK
            </Button>
          ) : msg.kind === "transaction_destroy_notification" ? (
            <Button
              size="sm"
              variant="destructive"
              disabled={isPendingAction}
              onClick={() => {
                const desc = parsed?.description ?? "";
                const confirmText = isPt
                  ? `Tem certeza que deseja excluir esta transação${desc ? `: ${desc}` : ""}?`
                  : `Are you sure you want to delete this transaction${desc ? `: ${desc}` : ""}?`;
                if (window.confirm(confirmText)) {
                  onAction("apply");
                }
              }}
            >
              {isPt ? "Excluir" : "Delete"}
            </Button>
          ) : (
            <Button
              size="sm"
              className={
                parsed?.action === "update"
                  ? "bg-amber-500 text-stone-950 hover:bg-amber-600"
                  : "bg-emerald-600 text-white hover:bg-emerald-700"
              }
              disabled={isPendingAction}
              onClick={() => onAction("apply")}
            >
              {parsed?.action === "update"
                ? isPt
                  ? "Corrigir"
                  : "Update"
                : isPt
                  ? "Criar"
                  : "Apply"}
            </Button>
          )}
          {msg.action_state === "pending" && (
            <Button
              size="sm"
              variant="outline"
              disabled={isPendingAction}
              onClick={() => onAction("reject")}
            >
              {isPt ? "Rejeitar" : "Reject"}
            </Button>
          )}
        </div>
      )}

      {canRecipientRevert && (
        <div className="mt-3 flex flex-wrap gap-2">
          {msg.auto_applied && !msg.acknowledged && (
            <Button
              size="sm"
              className="bg-emerald-600 text-white hover:bg-emerald-700"
              disabled={isPendingAction}
              onClick={() => onAction("acknowledge")}
            >
              OK
            </Button>
          )}
          <Button
            size="sm"
            variant="outline"
            className="border-rose-300 text-rose-700 hover:bg-rose-50 dark:border-rose-800 dark:text-rose-300"
            disabled={isPendingAction}
            onClick={() => onAction("revert")}
          >
            {isPt ? "Reverter" : "Revert"}
          </Button>
        </div>
      )}

      {senderTxPath && (
        <div className="mt-3">
          <Button
            size="sm"
            variant="outline"
            onClick={() => onNavigate(senderTxPath)}
            className="gap-1.5"
          >
            <ExternalLink className="size-3.5" />
            <span>{isPt ? "Ver transação" : "View transaction"}</span>
          </Button>
        </div>
      )}
      </div>
    </div>
  );
}
