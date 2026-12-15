import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ApiClientError, createEntityApi, listEntities } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";

export function EntitiesPage() {
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const t = getTranslations(locale);

  const [entityName, setEntityName] = useState("");
  const [errorText, setErrorText] = useState<string | null>(null);

  const entitiesQuery = useQuery({
    queryKey: ["entities"],
    queryFn: listEntities,
  });

  const createMutation = useMutation({
    mutationFn: () => createEntityApi({ entity_name: entityName.trim() }),
    onSuccess: async () => {
      setErrorText(null);
      setEntityName("");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
    },
    onError: (err) => {
      setErrorText(
        err instanceof ApiClientError
          ? translateErrorKey(locale, err.body.error_key)
          : translateErrorKey(locale),
      );
    },
  });

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!entityName.trim()) return;
    createMutation.mutate();
  };

  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];

  return (
    <main className="mx-auto max-w-4xl space-y-6 px-4 py-8">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      <Card>
        <CardHeader>
          <CardTitle>{t.entitiesTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="flex flex-wrap gap-2" onSubmit={handleSubmit}>
            <Input
              className="max-w-xs"
              placeholder={t.entityNamePlaceholder}
              value={entityName}
              onChange={(e) => setEntityName(e.target.value)}
              required
            />
            <Button type="submit" disabled={createMutation.isPending}>
              {t.addEntity}
            </Button>
          </form>

          <ul className="divide-y divide-border rounded-md border border-border text-sm">
            {entities.map((ent) => (
              <li
                key={ent.id}
                className="flex flex-wrap items-center justify-between gap-2 p-3"
              >
                <div className="flex items-center gap-2">
                  <span className="font-medium">{ent.entity_name}</span>
                  {ent.built_in && <Badge variant="secondary">Built-in</Badge>}
                  <Badge variant={ent.active ? "secondary" : "outline"}>
                    {ent.active ? "Active" : "Inactive"}
                  </Badge>
                </div>
                <span className="text-xs text-muted-foreground">
                  {ent.friendship_id ? "Shared friend" : `#${ent.id}`}
                </span>
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
    </main>
  );
}
