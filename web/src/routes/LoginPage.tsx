import { KeyRound, Mail } from "lucide-react";
import { useState, type FormEvent } from "react";
import { LocaleButtons } from "@/components/AppFooter";
import { Badge } from "@/components/ui/badge";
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
    <div className="flex min-h-screen flex-col justify-center bg-black px-4 py-8 text-white antialiased sm:px-6 md:px-8">
      <img
        src="/images/logo.png"
        alt="30 Fev"
        className="mx-auto h-52 w-auto -translate-y-4 object-contain sm:h-64 sm:-translate-y-6"
      />
      <h2 className="mt-2 text-center text-2xl font-bold tracking-tight text-white md:text-5xl">
        {t.loginTitle}
      </h2>
      <p className="mt-2 text-center text-sm text-slate-300">
        {t.loginSubtitle}
      </p>

      <div className="mt-6 sm:mx-auto sm:w-full md:max-w-md">
        <div className="rounded-lg bg-white p-8 text-slate-900 shadow-md">
          <form className="space-y-6" onSubmit={handleSubmit}>
            {errorMessage && (
              <Badge variant="destructive" className="w-full justify-start py-1.5">
                {errorMessage}
              </Badge>
            )}

            <div>
              <label
                htmlFor="login-email"
                className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
              >
                {t.emailLabel}
              </label>
              <div className="relative flex items-center text-blue-700">
                <Mail className="pointer-events-none absolute left-3 h-4 w-4 text-blue-700" />
                <input
                  id="login-email"
                  type="email"
                  autoComplete="email"
                  autoFocus
                  placeholder={t.emailLabel}
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  required
                  className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                />
              </div>
            </div>

            <div>
              <label
                htmlFor="login-password"
                className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
              >
                {t.passwordLabel}
              </label>
              <div className="relative flex items-center text-blue-700">
                <KeyRound className="pointer-events-none absolute left-3 h-4 w-4 text-blue-700" />
                <input
                  id="login-password"
                  type="password"
                  autoComplete="current-password"
                  placeholder={t.passwordLabel}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  required
                  className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                />
              </div>
            </div>

            <div className="flex justify-center">
              <button
                type="submit"
                disabled={pending}
                className="inline-flex min-w-40 items-center justify-center rounded-md bg-indigo-600 px-6 py-2.5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-indigo-500 disabled:opacity-60"
              >
                {pending ? t.submitting : t.signIn}
              </button>
            </div>
          </form>
        </div>
      </div>

      <div className="mt-5 flex items-center justify-center gap-3 sm:mx-auto sm:w-full md:max-w-md">
        <LocaleButtons />
        <a
          className="text-sm text-gray-500 hover:text-gray-300"
          href="https://rickhpotter.github.io/30fev_docs.ts/"
          target="_blank"
          rel="noreferrer"
        >
          {t.docsLabel}
        </a>
      </div>
    </div>
  );
}
