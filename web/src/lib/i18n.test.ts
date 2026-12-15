import { describe, expect, it } from "vitest";
import { getTranslations, normalizeLocale, translateErrorKey } from "@/lib/i18n";

describe("i18n", () => {
  it("normalizes locales and translates backend error keys", () => {
    expect(normalizeLocale("pt-BR")).toBe("pt-BR");
    expect(normalizeLocale("unknown")).toBe("en");

    expect(getTranslations("pt-BR").settingsTitle).toBe("Perfil e Preferências");
    expect(translateErrorKey("en", "invalid_credentials")).toBe(
      "Invalid email or password.",
    );
    expect(translateErrorKey("pt-BR", "invalid_credentials")).toBe(
      "E-mail ou senha inválidos.",
    );
    expect(translateErrorKey("en", "unmapped_key")).toBe(
      "Request failed. Please try again.",
    );
  });
});
