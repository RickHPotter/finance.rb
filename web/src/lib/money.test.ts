import { describe, expect, it } from "vitest";
import { formatCents } from "@/lib/money";

describe("formatCents", () => {
  it("formats integer cents in BRL with sign after currency symbol", () => {
    expect(formatCents(12345, "pt-BR")).toBe("R$ 123,45");
    expect(formatCents(-320, "en-US")).toBe("R$ -3.20");
    expect(formatCents(-320, "pt-BR")).toBe("R$ -3,20");
    expect(formatCents(-500, "en-US")).toBe("R$ -5.00");
    expect(formatCents(0, "en-US")).toBe("R$ 0.00");
  });
});
