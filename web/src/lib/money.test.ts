import { describe, expect, it } from "vitest";
import { formatCents } from "@/lib/money";

describe("formatCents", () => {
  it("formats integer cents in BRL without floating-point drift", () => {
    expect(formatCents(12345, "pt-BR")).toContain("123,45");
    expect(formatCents(-500, "en-US")).toContain("5.00");
  });
});
