import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DesktopUpdateController,
  triggerDesktopUpdateCheck,
} from "@/components/DesktopUpdateController";

const pushToastMock = vi.fn();

vi.mock("@/lib/auth-context", () => ({
  useAuth: () => ({ locale: "en" }),
}));

vi.mock("@/lib/notifications", () => ({
  useNotifications: () => ({ pushToast: pushToastMock }),
}));

describe("DesktopUpdateController", () => {
  afterEach(() => {
    cleanup();
    pushToastMock.mockReset();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    vi.restoreAllMocks();
  });

  it("is a no-op outside Tauri webview", () => {
    render(<DesktopUpdateController />);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("stays hidden when check_for_update returns null", async () => {
    const invoke = vi.fn().mockResolvedValue(null);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("check_for_update");
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("stays hidden when check_for_update rejects", async () => {
    const invoke = vi.fn().mockRejectedValue(new Error("offline"));
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("check_for_update");
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("renders update prompt and invokes install_update on click", async () => {
    const invoke = vi.fn().mockImplementation((cmd: string) => {
      if (cmd === "check_for_update") {
        return Promise.resolve({
          version: "0.3.0",
          currentVersion: "0.2.0",
          body: "Bug fixes and improvements",
        });
      }
      if (cmd === "install_update") {
        return Promise.resolve(true);
      }
      return Promise.resolve(null);
    });
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);

    expect(await screen.findByRole("dialog")).toHaveTextContent("Update available: v0.3.0");
    expect(screen.getByText("Current: v0.2.0")).toBeInTheDocument();
    expect(screen.getByText("Bug fixes and improvements")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Update & restart" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("install_update");
    });
  });

  it("shows an error and re-enables button when install_update fails", async () => {
    const invoke = vi.fn().mockImplementation((cmd: string) => {
      if (cmd === "check_for_update") {
        return Promise.resolve({
          version: "0.3.0",
          currentVersion: "0.2.0",
        });
      }
      return Promise.reject(new Error("network error"));
    });
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);

    const installBtn = await screen.findByRole("button", { name: "Update & restart" });
    fireEvent.click(installBtn);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Failed to install update. Please try again.",
    );
    expect(screen.getByRole("button", { name: "Update & restart" })).not.toBeDisabled();
  });

  it("dismisses prompt when Later is clicked", async () => {
    const invoke = vi.fn().mockResolvedValue({
      version: "0.3.0",
      currentVersion: "0.2.0",
    });
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);

    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    fireEvent.click(screen.getByText("Later"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows up-to-date toast when manual check returns null", async () => {
    const invoke = vi.fn().mockResolvedValue(null);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledTimes(1);
    });
    expect(pushToastMock).not.toHaveBeenCalled();

    triggerDesktopUpdateCheck();
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledTimes(2);
      expect(pushToastMock).toHaveBeenCalledWith(
        "info",
        "You are already on the latest version.",
      );
    });
  });

  it("re-opens dismissed prompt when manual check finds an update", async () => {
    const invoke = vi.fn().mockResolvedValue({
      version: "0.3.1",
      currentVersion: "0.3.0",
    });
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopUpdateController />);
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    fireEvent.click(screen.getByText("Later"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    triggerDesktopUpdateCheck();
    expect(await screen.findByRole("dialog")).toHaveTextContent("Update available: v0.3.1");
  });
});
