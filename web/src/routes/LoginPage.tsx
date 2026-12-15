import { useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ApiClientError } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";

export function LoginPage({ onSuccess }: { onSuccess?: () => void }) {
  const { login, locale } = useAuth();
  const t = getTranslations(locale);

  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setErrorMessage(null);
    setPending(true);
    try {
      await login(email, password);
      onSuccess?.();
    } catch (err) {
      if (err instanceof ApiClientError) {
        setErrorMessage(translateErrorKey(locale, err.body.error_key));
      } else {
        setErrorMessage(translateErrorKey(locale));
      }
    } finally {
      setPending(false);
    }
  };

  return (
    <main className="mx-auto flex min-h-[75vh] max-w-md flex-col justify-center px-4">
      <Card>
        <CardHeader>
          <CardTitle>{t.loginTitle}</CardTitle>
          <p className="text-sm text-muted-foreground">{t.loginSubtitle}</p>
        </CardHeader>
        <CardContent>
          <form className="space-y-4" onSubmit={handleSubmit}>
            {errorMessage && (
              <Badge variant="destructive" className="w-full justify-start py-1.5">
                {errorMessage}
              </Badge>
            )}
            <div className="space-y-1.5">
              <Label htmlFor="login-email">{t.emailLabel}</Label>
              <Input
                id="login-email"
                type="email"
                autoComplete="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="login-password">{t.passwordLabel}</Label>
              <Input
                id="login-password"
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
              />
            </div>
            <Button type="submit" className="w-full" disabled={pending}>
              {pending ? t.submitting : t.signIn}
            </Button>
          </form>
        </CardContent>
      </Card>
    </main>
  );
}
