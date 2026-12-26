import { describe, expect, it } from "vitest";
import {
  syncDraftExchangesForDuplicate,
  type DraftEntityExchange,
} from "@/components/transaction-form/EntityExchangeModal";

describe("syncDraftExchangesForDuplicate", () => {
  it("updates price, price_to_be_returned, and exchange prices when parent price changes", () => {
    const prev: Record<number, DraftEntityExchange> = {
      10: {
        entity_id: 10,
        price: 10000,
        price_to_be_returned: 10000,
        loan_return_percentage: 100,
        exchanges: [
          {
            bound_type: "card_bound",
            exchange_type: "monetary",
            price: 10000,
            date: "2026-12-20",
            month: 12,
            year: 2026,
            paid: true,
            locked: true,
          },
        ],
      },
    };

    const next = syncDraftExchangesForDuplicate({
      prev,
      selectedEntityIds: [10],
      parentPriceCents: -25000,
      installmentsCount: 1,
      defaultDate: "2026-12-26",
      firstBillingDate: "2027-01-10",
      cardDueDateDay: 10,
      isCardTransaction: true,
      isNonCreditCard: false,
    });

    expect(next[10].price).toBe(25000);
    expect(next[10].price_to_be_returned).toBe(25000);
    expect(next[10].loan_return_percentage).toBe(100);
    expect(next[10].exchanges).toHaveLength(1);
    expect(next[10].exchanges[0]).toMatchObject({
      bound_type: "card_bound",
      exchange_type: "monetary",
      price: 25000,
      date: "2027-01-10",
      month: 1,
      year: 2027,
      paid: false,
      locked: false,
    });
  });

  it("increases exchanges count (1 -> 3), splits prices, and advances dates/months/years", () => {
    const prev: Record<number, DraftEntityExchange> = {
      10: {
        entity_id: 10,
        price: 10000,
        price_to_be_returned: 10000,
        loan_return_percentage: 100,
        exchanges: [
          {
            bound_type: "card_bound",
            exchange_type: "monetary",
            price: 10000,
            date: "2026-11-15",
            month: 11,
            year: 2026,
            paid: false,
            locked: false,
          },
        ],
      },
    };

    const next = syncDraftExchangesForDuplicate({
      prev,
      selectedEntityIds: [10],
      parentPriceCents: -10000,
      installmentsCount: 3,
      defaultDate: "2026-11-20",
      firstBillingDate: "2026-12-15",
      cardDueDateDay: 15,
      isCardTransaction: true,
      isNonCreditCard: false,
    });

    expect(next[10].exchanges).toHaveLength(3);
    expect(next[10].exchanges.map((r) => r.price)).toEqual([3334, 3333, 3333]);
    expect(next[10].exchanges.map((r) => `${r.date}:${r.month}/${r.year}`)).toEqual([
      "2026-12-15:12/2026",
      "2027-01-15:1/2027",
      "2027-02-15:2/2027",
    ]);
  });

  it("decreases exchanges count (3 -> 1) even when prior rows were locked/paid", () => {
    const prev: Record<number, DraftEntityExchange> = {
      10: {
        entity_id: 10,
        price: 30000,
        price_to_be_returned: 30000,
        loan_return_percentage: 100,
        exchanges: [
          {
            bound_type: "card_bound",
            exchange_type: "monetary",
            price: 10000,
            date: "2026-12-10",
            month: 12,
            year: 2026,
            paid: true,
            locked: true,
          },
          {
            bound_type: "card_bound",
            exchange_type: "monetary",
            price: 10000,
            date: "2027-01-10",
            month: 1,
            year: 2027,
            paid: true,
            locked: true,
          },
          {
            bound_type: "card_bound",
            exchange_type: "monetary",
            price: 10000,
            date: "2027-02-10",
            month: 2,
            year: 2027,
            paid: true,
            locked: true,
          },
        ],
      },
    };

    const next = syncDraftExchangesForDuplicate({
      prev,
      selectedEntityIds: [10],
      parentPriceCents: -15000,
      installmentsCount: 1,
      defaultDate: "2026-12-26",
      firstBillingDate: "2027-01-10",
      cardDueDateDay: 10,
      isCardTransaction: true,
      isNonCreditCard: false,
    });

    expect(next[10].exchanges).toHaveLength(1);
    expect(next[10].exchanges[0]).toMatchObject({
      price: 15000,
      date: "2027-01-10",
      paid: false,
      locked: false,
    });
  });

  it("preserves bound_type and exchange_type across a zero-price chain reset", () => {
    const initial: Record<number, DraftEntityExchange> = {
      10: {
        entity_id: 10,
        price: 10000,
        price_to_be_returned: 10000,
        loan_return_percentage: 100,
        exchanges: [
          {
            bound_type: "card_bound",
            exchange_type: "non_monetary",
            price: 10000,
            date: "2027-01-10",
            month: 1,
            year: 2027,
            paid: false,
            locked: false,
          },
        ],
      },
    };

    const afterReset = syncDraftExchangesForDuplicate({
      prev: initial,
      selectedEntityIds: [10],
      parentPriceCents: 0,
      installmentsCount: 2,
      defaultDate: "2026-12-26",
      firstBillingDate: "2027-01-10",
      cardDueDateDay: 10,
      isCardTransaction: true,
      isNonCreditCard: false,
    });

    expect(afterReset[10].exchanges).toEqual([]);
    expect(afterReset[10].price).toBe(0);
    expect(afterReset[10].price_to_be_returned).toBe(0);
    expect(afterReset[10].default_bound_type).toBe("card_bound");
    expect(afterReset[10].default_exchange_type).toBe("non_monetary");

    const afterNextPrice = syncDraftExchangesForDuplicate({
      prev: afterReset,
      selectedEntityIds: [10],
      parentPriceCents: -12000,
      installmentsCount: 2,
      defaultDate: "2026-12-26",
      firstBillingDate: "2027-02-10",
      cardDueDateDay: 10,
      isCardTransaction: true,
      isNonCreditCard: false,
    });

    expect(afterNextPrice[10].exchanges).toHaveLength(2);
    expect(afterNextPrice[10].exchanges[0]).toMatchObject({
      bound_type: "card_bound",
      exchange_type: "non_monetary",
      price: 6000,
      date: "2027-02-10",
      month: 2,
      year: 2027,
    });
    expect(afterNextPrice[10].exchanges[1]).toMatchObject({
      bound_type: "card_bound",
      exchange_type: "non_monetary",
      price: 6000,
      date: "2027-03-10",
      month: 3,
      year: 2027,
    });
  });

  it("shifts standalone dates to defaultDate + 1 day and returns prev when unchanged", () => {
    const prev: Record<number, DraftEntityExchange> = {
      10: {
        entity_id: 10,
        price: 5000,
        price_to_be_returned: 5000,
        loan_return_percentage: 100,
        exchanges: [
          {
            bound_type: "standalone",
            exchange_type: "monetary",
            price: 5000,
            date: "2026-12-20",
            month: 12,
            year: 2026,
            paid: false,
            locked: false,
          },
        ],
      },
    };

    const shifted = syncDraftExchangesForDuplicate({
      prev,
      selectedEntityIds: [10],
      parentPriceCents: -5000,
      installmentsCount: 1,
      defaultDate: "2026-12-26",
      isCardTransaction: false,
      isNonCreditCard: true,
    });

    expect(shifted[10].exchanges[0].date).toBe("2026-12-27");

    const idempotent = syncDraftExchangesForDuplicate({
      prev: shifted,
      selectedEntityIds: [10],
      parentPriceCents: -5000,
      installmentsCount: 1,
      defaultDate: "2026-12-26",
      isCardTransaction: false,
      isNonCreditCard: true,
    });

    expect(idempotent).toBe(shifted);
  });
});
