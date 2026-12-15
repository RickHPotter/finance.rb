import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  fetchConversation,
  listConversations,
  listFriendships,
  resolveConversationApi,
  sendMessageApi,
  setConversationFlagApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

type FilterValue = "active" | "unread" | "archived" | "muted";

export function ConversationsPage() {
  const queryClient = useQueryClient();
  const { locale, me } = useAuth();
  const t = getTranslations(locale);

  const [filter, setFilter] = useState<FilterValue>("active");
  const [selectedPublicId, setSelectedPublicId] = useState<string | null>(null);
  const [draftBody, setDraftBody] = useState("");

  const listQuery = useQuery({
    queryKey: ["conversations", filter],
    queryFn: () => listConversations(filter),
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

  const sendMutation = useMutation({
    mutationFn: (body: string) => sendMessageApi(selectedPublicId!, { body }),
    onSuccess: async () => {
      setDraftBody("");
      await queryClient.invalidateQueries({ queryKey: ["conversation", selectedPublicId] });
      await queryClient.invalidateQueries({ queryKey: ["conversations"] });
    },
  });

  const resolveMutation = useMutation({
    mutationFn: (friendshipPublicId: string) =>
      resolveConversationApi({ friendship_public_id: friendshipPublicId }),
    onSuccess: async (conv) => {
      setSelectedPublicId(conv.public_id);
      await queryClient.invalidateQueries({ queryKey: ["conversations"] });
    },
  });

  const handleSend = (event: FormEvent) => {
    event.preventDefault();
    if (selectedPublicId && draftBody.trim()) {
      sendMutation.mutate(draftBody.trim());
    }
  };

  const acceptedFriends =
    friendshipsQuery.data?.friendships.filter((f) => f.state === "accepted") ?? [];

  return (
    <main className="mx-auto grid max-w-5xl gap-6 px-4 py-8 md:grid-cols-3">
      <Card className="md:col-span-1">
        <CardHeader className="space-y-3">
          <div className="flex items-center justify-between">
            <CardTitle>{t.inboxTitle}</CardTitle>
            {listQuery.data && listQuery.data.total_unread > 0 && (
              <Badge>{listQuery.data.total_unread}</Badge>
            )}
          </div>
          <div className="flex flex-wrap gap-1">
            {(
              [
                ["active", t.filterActive],
                ["unread", t.filterUnread],
                ["archived", t.filterArchived],
                ["muted", t.filterMuted],
              ] as const
            ).map(([key, label]) => (
              <Button
                key={key}
                size="sm"
                variant={filter === key ? "default" : "outline"}
                onClick={() => setFilter(key)}
              >
                {label}
              </Button>
            ))}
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
            {listQuery.data?.conversations.length === 0 && (
              <li className="p-3 text-xs text-muted-foreground">{t.noConversations}</li>
            )}
            {listQuery.data?.conversations.map((conv) => (
              <li key={conv.public_id}>
                <button
                  type="button"
                  onClick={() => setSelectedPublicId(conv.public_id)}
                  className="flex w-full items-start justify-between gap-2 p-3 text-left text-sm hover:bg-secondary/60"
                >
                  <div className="min-w-0">
                    <div className="truncate font-medium">
                      {conv.counterpart_display_name ?? conv.counterpart_email}
                    </div>
                    {conv.last_message_body && (
                      <div className="truncate text-xs text-muted-foreground">
                        {conv.last_message_body}
                      </div>
                    )}
                  </div>
                  {conv.unread_count > 0 && <Badge>{conv.unread_count}</Badge>}
                </button>
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>

      <Card className="md:col-span-2">
        <CardHeader className="flex flex-row items-center justify-between space-y-0">
          <CardTitle>
            {detailQuery.data?.conversation.counterpart_display_name ??
              detailQuery.data?.conversation.counterpart_email ??
              t.inboxTitle}
          </CardTitle>
          {detailQuery.data && (
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  const action = detailQuery.data.conversation.archived_at
                    ? "unarchive"
                    : "archive";
                  void setConversationFlagApi(
                    detailQuery.data.conversation.public_id,
                    action,
                  ).then(() => {
                    void queryClient.invalidateQueries({ queryKey: ["conversations"] });
                    void queryClient.invalidateQueries({
                      queryKey: ["conversation", selectedPublicId],
                    });
                  });
                }}
              >
                {detailQuery.data.conversation.archived_at
                  ? t.unarchiveChat
                  : t.archiveChat}
              </Button>
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  const action = detailQuery.data.conversation.muted_at
                    ? "unmute"
                    : "mute";
                  void setConversationFlagApi(
                    detailQuery.data.conversation.public_id,
                    action,
                  ).then(() => {
                    void queryClient.invalidateQueries({ queryKey: ["conversations"] });
                    void queryClient.invalidateQueries({
                      queryKey: ["conversation", selectedPublicId],
                    });
                  });
                }}
              >
                {detailQuery.data.conversation.muted_at ? t.unmuteChat : t.muteChat}
              </Button>
            </div>
          )}
        </CardHeader>
        <CardContent className="space-y-4">
          {detailQuery.data ? (
            <>
              <div className="max-h-96 space-y-2 overflow-y-auto rounded-md border border-border p-3">
                {detailQuery.data.messages.map((msg) => {
                  const isMine = msg.user_id === me?.user.id;
                  return (
                    <div
                      key={msg.id}
                      className={`rounded-md p-2.5 text-sm ${
                        isMine ? "ml-8 bg-secondary" : "mr-8 border border-border"
                      }`}
                    >
                      <div className="mb-1 flex items-center justify-between text-xs text-muted-foreground">
                        <span>{msg.author_display_name ?? msg.author_email}</span>
                        {msg.action_state && (
                          <Badge variant="outline">{msg.action_state}</Badge>
                        )}
                      </div>
                      <p>{msg.body}</p>
                    </div>
                  );
                })}
              </div>

              <form className="flex gap-2" onSubmit={handleSend}>
                <Input
                  placeholder={t.messagePlaceholder}
                  value={draftBody}
                  onChange={(e) => setDraftBody(e.target.value)}
                />
                <Button type="submit" disabled={sendMutation.isPending}>
                  {t.sendMessage}
                </Button>
              </form>
            </>
          ) : (
            <p className="text-sm text-muted-foreground">{t.noConversations}</p>
          )}
        </CardContent>
      </Card>
    </main>
  );
}
