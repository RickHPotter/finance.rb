export type Locale = "en" | "pt-BR";

const EN = {
  appName: "Finance",
  navStatus: "Status",
  navFriends: "Friends",
  navSettings: "Settings",
  signIn: "Sign in",
  signOut: "Sign out",
  activeContext: "Active context",
  loginTitle: "Sign in to Finance",
  loginSubtitle: "Authenticate with your existing account credentials",
  emailLabel: "Email",
  passwordLabel: "Password",
  submitting: "Signing in...",
  settingsTitle: "Profile & Preferences",
  firstName: "First name",
  lastName: "Last name",
  localeLabel: "Language",
  timezoneLabel: "Timezone",
  themeLabel: "Theme",
  landingPageLabel: "Landing page",
  saveChanges: "Save changes",
  savedNotice: "Profile and preferences saved.",
  contextsTitle: "Contexts",
  newContextPlaceholder: "New scenario name",
  createContext: "Create context",
  switchContext: "Switch",
  archiveContext: "Archive",
  unarchiveContext: "Unarchive",
  deleteContext: "Delete",
  mainBadge: "Main",
  archivedBadge: "Archived",
  friendsTitle: "Friends",
  friendIdentifierPlaceholder: "Friend email or public ID",
  sendFriendRequest: "Send request",
  acceptFriend: "Accept",
  rejectFriend: "Reject",
  blockFriend: "Block",
  removeFriend: "Remove",
  autoAcceptLabel: "Auto-accept shared messages",
  errors: {
    invalid_credentials: "Invalid email or password.",
    email_not_confirmed: "Please confirm your email before signing in.",
    invalid_credentials_payload: "Email and password are required.",
    invalid_locale: "Unsupported language selected.",
    invalid_timezone: "Invalid timezone.",
    context_name_taken: "A context with this name already exists.",
    cannot_friend_self: "You cannot add yourself as a friend.",
    friendship_already_exists: "Friendship already exists.",
    user_not_found: "User not found.",
    generic: "Request failed. Please try again.",
  } as Record<string, string>,
};

const PT_BR: typeof EN = {
  appName: "Finance",
  navStatus: "Status",
  navFriends: "Amigos",
  navSettings: "Configurações",
  signIn: "Entrar",
  signOut: "Sair",
  activeContext: "Contexto ativo",
  loginTitle: "Entrar no Finance",
  loginSubtitle: "Autentique com as credenciais da sua conta",
  emailLabel: "E-mail",
  passwordLabel: "Senha",
  submitting: "Entrando...",
  settingsTitle: "Perfil e Preferências",
  firstName: "Nome",
  lastName: "Sobrenome",
  localeLabel: "Idioma",
  timezoneLabel: "Fuso horário",
  themeLabel: "Tema",
  landingPageLabel: "Página inicial",
  saveChanges: "Salvar alterações",
  savedNotice: "Perfil e preferências salvos.",
  contextsTitle: "Contextos",
  newContextPlaceholder: "Nome do novo cenário",
  createContext: "Criar contexto",
  switchContext: "Alternar",
  archiveContext: "Arquivar",
  unarchiveContext: "Desarquivar",
  deleteContext: "Excluir",
  mainBadge: "Principal",
  archivedBadge: "Arquivado",
  friendsTitle: "Amigos",
  friendIdentifierPlaceholder: "E-mail ou ID público do amigo",
  sendFriendRequest: "Enviar solicitação",
  acceptFriend: "Aceitar",
  rejectFriend: "Recusar",
  blockFriend: "Bloquear",
  removeFriend: "Remover",
  autoAcceptLabel: "Aceitar automaticamente mensagens compartilhadas",
  errors: {
    invalid_credentials: "E-mail ou senha inválidos.",
    email_not_confirmed: "Confirme seu e-mail antes de entrar.",
    invalid_credentials_payload: "E-mail e senha são obrigatórios.",
    invalid_locale: "Idioma não suportado.",
    invalid_timezone: "Fuso horário inválido.",
    context_name_taken: "Já existe um contexto com este nome.",
    cannot_friend_self: "Você não pode adicionar a si mesmo.",
    friendship_already_exists: "Esta amizade já existe.",
    user_not_found: "Usuário não encontrado.",
    generic: "A solicitação falhou. Tente novamente.",
  },
};

const DICTIONARIES: Record<Locale, typeof EN> = {
  en: EN,
  "pt-BR": PT_BR,
};

export function normalizeLocale(raw?: string | null): Locale {
  return raw === "pt-BR" ? "pt-BR" : "en";
}

export function getTranslations(locale: Locale) {
  return DICTIONARIES[locale];
}

export function translateErrorKey(locale: Locale, errorKey?: string): string {
  const dict = DICTIONARIES[locale];
  if (errorKey && dict.errors[errorKey]) {
    return dict.errors[errorKey];
  }
  return dict.errors.generic;
}
