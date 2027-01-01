import { KeyRound, Mail, User, Users } from "lucide-react";
import { useState, type FormEvent } from "react";
import { LocaleButtons } from "@/components/AppFooter";
import { Badge } from "@/components/ui/badge";
import { ApiClientError, forgotPasswordApi, resetPasswordApi } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";

type AuthMode = "sign_in" | "sign_up" | "forgot_password" | "reset_password";

export function LoginPage({ onSuccess }: { onSuccess?: () => void }) {
  const { login, register, locale } = useAuth();
  const t = getTranslations(locale);
  const isPt = locale === "pt-BR";

  const initialResetToken =
    typeof window !== "undefined"
      ? (new URLSearchParams(window.location.search).get("reset_token")?.trim() ?? "")
      : "";

  const [mode, setMode] = useState<AuthMode>(
    initialResetToken ? "reset_password" : "sign_in",
  );
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [passwordConfirmation, setPasswordConfirmation] = useState("");
  const [resetToken, setResetToken] = useState(initialResetToken);
  const [rememberMe, setRememberMe] = useState(true);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [infoMessage, setInfoMessage] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  const switchMode = (next: AuthMode) => {
    setMode(next);
    setErrorMessage(null);
    setInfoMessage(null);
  };

  const handleApiErr = (err: unknown) => {
    if (err instanceof ApiClientError) {
      setErrorMessage(translateErrorKey(locale, err.body.error_key));
    } else {
      setErrorMessage(translateErrorKey(locale));
    }
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setErrorMessage(null);
    setInfoMessage(null);
    setPending(true);
    try {
      if (mode === "sign_in") {
        await login(email, password, rememberMe);
        onSuccess?.();
      } else if (mode === "sign_up") {
        await register({
          first_name: firstName,
          last_name: lastName,
          email,
          password,
          password_confirmation: passwordConfirmation,
          locale,
        });
        onSuccess?.();
      } else if (mode === "forgot_password") {
        await forgotPasswordApi(email);
        setInfoMessage(
          isPt
            ? "Se o e-mail estiver cadastrado, as instruções de redefinição foram registradas."
            : "If this email is registered, password reset instructions have been issued.",
        );
      } else {
        await resetPasswordApi({
          token: resetToken,
          password,
          password_confirmation: passwordConfirmation,
        });
        setPassword("");
        setPasswordConfirmation("");
        setResetToken("");
        setMode("sign_in");
        setInfoMessage(
          isPt
            ? "Senha redefinida com sucesso. Faça login com sua nova senha."
            : "Password reset successfully. Sign in with your new password.",
        );
      }
    } catch (err) {
      handleApiErr(err);
    } finally {
      setPending(false);
    }
  };

  const heading =
    mode === "sign_up"
      ? isPt
        ? "Crie sua conta"
        : "Create your account"
      : mode === "forgot_password"
        ? isPt
          ? "Esqueceu sua senha?"
          : "Forgot your password?"
        : mode === "reset_password"
          ? isPt
            ? "Redefinir senha"
            : "Reset password"
          : t.loginTitle;

  const submitLabel =
    mode === "sign_up"
      ? isPt
        ? "Cadastrar"
        : "Sign up"
      : mode === "forgot_password"
        ? isPt
          ? "Enviar instruções"
          : "Send reset instructions"
        : mode === "reset_password"
          ? isPt
            ? "Alterar senha"
            : "Reset password"
          : t.signIn;

  return (
    <div className="flex flex-col justify-start bg-black px-4 pt-6 pb-8 text-white antialiased sm:px-6 sm:pt-10 md:px-8">
      <img
        src="/images/logo.png"
        alt="30 Fev"
        className="mx-auto h-52 w-auto -translate-y-4 object-contain sm:h-64 sm:-translate-y-6"
      />
      <h2 className="mt-2 text-center text-2xl font-bold tracking-tight text-white md:text-5xl">
        {heading}
      </h2>

      {mode === "sign_in" && (
        <p className="mt-1 text-center text-sm text-slate-300">
          {isPt ? "ou " : "or "}
          <button
            type="button"
            onClick={() => switchMode("sign_up")}
            className="cursor-pointer font-medium text-indigo-400 hover:text-indigo-300"
          >
            {isPt ? "Crie uma conta gratuita" : "Create a free account"}
          </button>
        </p>
      )}
      {mode === "sign_up" && (
        <p className="mt-1 text-center text-sm text-slate-300">
          {isPt ? "Já tem uma conta? " : "Already have an account? "}
          <button
            type="button"
            onClick={() => switchMode("sign_in")}
            className="cursor-pointer font-medium text-indigo-400 hover:text-indigo-300"
          >
            {t.signIn}
          </button>
        </p>
      )}
      {(mode === "forgot_password" || mode === "reset_password") && (
        <p className="mt-2 text-center text-sm text-slate-300">
          <button
            type="button"
            onClick={() => switchMode("sign_in")}
            className="cursor-pointer font-medium text-indigo-400 hover:text-indigo-300"
          >
            {isPt ? "Voltar para entrar" : "Back to sign in"}
          </button>
        </p>
      )}

      <div className="mt-6 sm:mx-auto sm:w-full md:max-w-md">
        <div className="rounded-lg bg-white p-8 text-slate-900 shadow-md">
          <form className="space-y-5" onSubmit={handleSubmit}>
            {errorMessage && (
              <Badge variant="destructive" className="w-full justify-start py-1.5">
                {errorMessage}
              </Badge>
            )}
            {infoMessage && (
              <div className="rounded-md border border-emerald-300 bg-emerald-50 px-3 py-2 text-xs font-medium text-emerald-900">
                {infoMessage}
              </div>
            )}

            {mode === "sign_up" && (
              <>
                <div>
                  <label
                    htmlFor="signup-first-name"
                    className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
                  >
                    {t.firstName}
                  </label>
                  <div className="relative flex items-center text-blue-700">
                    <User className="pointer-events-none absolute left-3 h-4 w-4 text-blue-700" />
                    <input
                      id="signup-first-name"
                      type="text"
                      autoComplete="given-name"
                      autoFocus
                      placeholder={t.firstName}
                      value={firstName}
                      onChange={(e) => setFirstName(e.target.value)}
                      required
                      className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                    />
                  </div>
                </div>

                <div>
                  <label
                    htmlFor="signup-last-name"
                    className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
                  >
                    {t.lastName}
                  </label>
                  <div className="relative flex items-center text-blue-700">
                    <Users className="pointer-events-none absolute left-3 h-4 w-4 text-blue-700" />
                    <input
                      id="signup-last-name"
                      type="text"
                      autoComplete="family-name"
                      placeholder={t.lastName}
                      value={lastName}
                      onChange={(e) => setLastName(e.target.value)}
                      required
                      className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                    />
                  </div>
                </div>
              </>
            )}

            {mode === "reset_password" && (
              <div>
                <label
                  htmlFor="reset-token"
                  className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
                >
                  {isPt ? "Token de redefinição" : "Reset token"}
                </label>
                <input
                  id="reset-token"
                  type="text"
                  autoFocus
                  placeholder={isPt ? "Cole o token recebido" : "Paste your reset token"}
                  value={resetToken}
                  onChange={(e) => setResetToken(e.target.value)}
                  required
                  className="w-full rounded-md border border-slate-300 bg-white px-3 py-2.5 font-mono text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                />
              </div>
            )}

            {mode !== "reset_password" && (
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
                    autoFocus={mode !== "sign_up"}
                    placeholder={t.emailLabel}
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    required
                    className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                  />
                </div>
              </div>
            )}

            {mode !== "forgot_password" && (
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
                    autoComplete={mode === "sign_in" ? "current-password" : "new-password"}
                    placeholder={t.passwordLabel}
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    required
                    className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                  />
                </div>
              </div>
            )}

            {(mode === "sign_up" || mode === "reset_password") && (
              <div>
                <label
                  htmlFor="password-confirmation"
                  className="mb-1 block text-xs font-semibold uppercase tracking-wide text-slate-500"
                >
                  {isPt ? "Confirmar senha" : "Confirm password"}
                </label>
                <div className="relative flex items-center text-blue-700">
                  <KeyRound className="pointer-events-none absolute left-3 h-4 w-4 text-blue-700" />
                  <input
                    id="password-confirmation"
                    type="password"
                    autoComplete="new-password"
                    placeholder={isPt ? "Confirmar senha" : "Confirm password"}
                    value={passwordConfirmation}
                    onChange={(e) => setPasswordConfirmation(e.target.value)}
                    required
                    className="w-full rounded-md border border-slate-300 bg-white py-2.5 pr-3 pl-10 text-sm text-slate-900 shadow-xs outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
                  />
                </div>
                <span className="mt-1 block text-xs text-slate-500">
                  {isPt ? "Mínimo de 6 caracteres" : "6 characters minimum"}
                </span>
              </div>
            )}

            {mode === "sign_in" && (
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="login-remember-me"
                  className="flex cursor-pointer items-center gap-2 text-sm text-slate-900"
                >
                  <input
                    id="login-remember-me"
                    type="checkbox"
                    checked={rememberMe}
                    onChange={(e) => setRememberMe(e.target.checked)}
                    className="h-4 w-4 rounded-sm border-slate-300 text-indigo-600 focus:ring-indigo-500"
                  />
                  <span>{isPt ? "Lembrar de mim" : "Remember me"}</span>
                </label>

                <button
                  type="button"
                  onClick={() => switchMode("forgot_password")}
                  className="cursor-pointer text-sm font-medium text-indigo-600 hover:text-indigo-500"
                >
                  {isPt ? "Esqueceu sua senha?" : "Forgot your password?"}
                </button>
              </div>
            )}

            {mode === "forgot_password" && (
              <div className="text-center text-xs">
                <button
                  type="button"
                  onClick={() => switchMode("reset_password")}
                  className="cursor-pointer font-medium text-indigo-600 hover:text-indigo-500"
                >
                  {isPt ? "Já tem um token de redefinição?" : "Have a reset token?"}
                </button>
              </div>
            )}

            <div className="flex justify-center">
              <button
                type="submit"
                disabled={pending}
                className="inline-flex min-w-40 cursor-pointer items-center justify-center rounded-md bg-indigo-600 px-6 py-2.5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-indigo-500 disabled:opacity-60"
              >
                {pending ? t.submitting : submitLabel}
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
          rel="noopener noreferrer"
        >
          {t.docsLabel}
        </a>
      </div>
    </div>
  );
}
