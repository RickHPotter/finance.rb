import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AuthProvider } from "@/lib/auth-context";
import { DonationPage } from "@/routes/DonationPage";

describe("DonationPage PIX tiers and modal parity", () => {
  it("renders all 6 PIX tiers, opens the QR modal, and copies the PIX Copia e Cola key", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/api/v1/auth/me")) {
        return Promise.resolve(new Response("{}", { status: 401 }));
      }
      return Promise.resolve(new Response("{}", { status: 404 }));
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <DonationPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Support Our Cause")).toBeInTheDocument();
      expect(screen.getByText("R$ 2.00")).toBeInTheDocument();
      expect(screen.getByText("R$ 5.00")).toBeInTheDocument();
      expect(screen.getByText("R$ 10.00")).toBeInTheDocument();
      expect(screen.getByText("R$ 15.00")).toBeInTheDocument();
      expect(screen.getByText("R$ 25.00")).toBeInTheDocument();
      expect(screen.getByText("R$ 50.00")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Contribute (R$ 5.00)" }));

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Complete Your Donation" })).toBeInTheDocument();
      expect(screen.getByRole("img", { name: "PIX QR Code" })).toBeInTheDocument();
    });

    const pixInput = screen.getByLabelText("PIX Copia e Cola") as HTMLInputElement;
    expect(pixInput.value).toContain("54045.00");

    fireEvent.click(screen.getByRole("button", { name: "Copy" }));

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(pixInput.value);
      expect(screen.getByRole("button", { name: "Copied!" })).toBeInTheDocument();
    });
  });
});
