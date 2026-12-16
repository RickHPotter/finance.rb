import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ApiClientError, createEntityApi, listEntities } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";

export function EntitiesPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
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
      if (view === "new") navigate("/entities");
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

  if (view === "new") {
    return (
      <FormScreenShell title={t.addEntity} backTo="/entities" errorText={errorText}>
        <form className="flex flex-wrap items-end gap-3" onSubmit={handleSubmit}>
          <div className="min-w-[240px] flex-1 space-y-1">
            <Label htmlFor="entity-name-input">{t.entityNamePlaceholder}</Label>
            <Input
              id="entity-name-input"
              placeholder={t.entityNamePlaceholder}
              value={entityName}
              onChange={(e) => setEntityName(e.target.value)}
              required
            />
          </div>
          <Button type="submit" disabled={createMutation.isPending}>
            {t.addEntity}
          </Button>
        </form>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>{t.entitiesTitle}</CardTitle>
          <IndexActionLink to="/entities/new" label={t.newEntity} />
        </CardHeader>
        <CardContent>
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
    </div>
  );
}
