import { describe, expect, it } from "vitest";
import { buildInstallmentDrafts } from "@/components/transaction-form/TransactionInstallmentsSection";

describe("buildInstallmentDrafts", () => {
  it("preserves previous installment day when expanding installments on a credit card", () => {
    const drafts = buildInstallmentDrafts({
      persistedInstallments: [
        {
          id: 101,
          number: 1,
          date: "2026-02-22T14:00",
          month: 2,
          year: 2026,
          price: -10000,
          paid: false,
        },
      ],
      priceCents: -10000,
      installmentsCount: 2,
      date: "2026-02-22T14:00",
      isNonCredit: false,
      dueDateDay: 29,
      daysUntilDueDate: 7,
    });

    expect(drafts).toHaveLength(2);
    expect(drafts[1].date).toBe("2026-03-22T14:00");
    expect(drafts[1].month).toBe(3);
    expect(drafts[1].year).toBe(2026);
    expect(drafts[0].priceCents).toBe(-5000);
    expect(drafts[1].priceCents).toBe(-5000);
  });
});
