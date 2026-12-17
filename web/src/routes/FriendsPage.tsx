import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  ApiClientError,
  createFriendshipApi,
  listFriendships,
  removeFriendshipApi,
  updateFriendshipApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";

export function FriendsPage() {
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const { notifyError } = useNotifications();
  const t = getTranslations(locale);

  const [identifier, setIdentifier] = useState("");

  const friendshipsQuery = useQuery({
    queryKey: ["friendships"],
    queryFn: listFriendships,
  });

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    notifyError(msg);
  };

  const createMutation = useMutation({
    mutationFn: (value: string) => createFriendshipApi({ identifier: value }),
    onSuccess: async () => {
      setIdentifier("");
      await queryClient.invalidateQueries({ queryKey: ["friendships"] });
    },
    onError: handleApiError,
  });

  const handleSend = (event: FormEvent) => {
    event.preventDefault();
    if (identifier.trim()) {
      createMutation.mutate(identifier.trim());
    }
  };

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t.friendsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="flex gap-2" onSubmit={handleSend}>
            <Input
              placeholder={t.friendIdentifierPlaceholder}
              value={identifier}
              onChange={(e) => setIdentifier(e.target.value)}
            />
            <Button type="submit" disabled={createMutation.isPending}>
              {t.sendFriendRequest}
            </Button>
          </form>

          <ul className="divide-y divide-border rounded-md border border-border">
            {friendshipsQuery.data?.friendships.map((f) => (
              <li
                key={f.public_id}
                className="flex flex-wrap items-center justify-between gap-2 p-3 text-sm"
              >
                <div className="space-y-0.5">
                  <div className="flex items-center gap-2">
                    <span className="font-medium">
                      {f.counterpart.display_name ?? f.counterpart.email}
                    </span>
                    <Badge variant="secondary">{f.state}</Badge>
                  </div>
                  <div className="text-xs text-muted-foreground">
                    {f.counterpart.email}
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {f.state === "pending" && !f.is_requester && (
                    <>
                      <Button
                        size="sm"
                        onClick={() => {
                          void updateFriendshipApi(f.public_id, { state: "accepted" })
                            .then(() =>
                              queryClient.invalidateQueries({ queryKey: ["friendships"] }),
                            )
                            .catch(handleApiError);
                        }}
                      >
                        {t.acceptFriend}
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => {
                          void updateFriendshipApi(f.public_id, { state: "rejected" })
                            .then(() =>
                              queryClient.invalidateQueries({ queryKey: ["friendships"] }),
                            )
                            .catch(handleApiError);
                        }}
                      >
                        {t.rejectFriend}
                      </Button>
                    </>
                  )}

                  {f.state === "accepted" && (
                    <label className="flex items-center gap-1.5 text-xs">
                      <input
                        type="checkbox"
                        checked={f.auto_accept_actionable_messages}
                        onChange={(e) => {
                          void updateFriendshipApi(f.public_id, {
                            auto_accept_actionable_messages: e.target.checked,
                          })
                            .then(() =>
                              queryClient.invalidateQueries({ queryKey: ["friendships"] }),
                            )
                            .catch(handleApiError);
                        }}
                      />
                      {t.autoAcceptLabel}
                    </label>
                  )}

                  {(f.state === "accepted" || (f.state === "pending" && f.is_requester)) && (
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        void removeFriendshipApi(f.public_id)
                          .then(() =>
                            queryClient.invalidateQueries({ queryKey: ["friendships"] }),
                          )
                          .catch(handleApiError);
                      }}
                    >
                      {t.removeFriend}
                    </Button>
                  )}

                  {f.state !== "blocked" && f.state !== "removed" && (
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        void updateFriendshipApi(f.public_id, { state: "blocked" })
                          .then(() =>
                            queryClient.invalidateQueries({ queryKey: ["friendships"] }),
                          )
                          .catch(handleApiError);
                      }}
                    >
                      {t.blockFriend}
                    </Button>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
