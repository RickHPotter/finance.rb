import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DesktopZoomController } from "@/components/DesktopZoomController";

describe("DesktopZoomController", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    vi.restoreAllMocks();
  });

  it("is a no-op outside Tauri webview", () => {
    render(<DesktopZoomController />);
    fireEvent.keyDown(window, { key: "=", ctrlKey: true });
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("zooms in, out, resets, clamps, and persists inside Tauri", () => {
    const invoke = vi.fn().mockResolvedValue(1);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopZoomController />);

    fireEvent.keyDown(window, { key: "=", ctrlKey: true });
    expect(invoke).toHaveBeenLastCalledWith("set_zoom_level", { scale: 1.1 });
    expect(screen.getByRole("status")).toHaveTextContent("110%");
    expect(window.localStorage.getItem("finance_desktop_zoom")).toBe("1.1");

    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    expect(invoke).toHaveBeenLastCalledWith("set_zoom_level", { scale: 1 });
    expect(screen.getByRole("status")).toHaveTextContent("100%");

    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    expect(invoke).toHaveBeenLastCalledWith("set_zoom_level", { scale: 0.9 });
    expect(screen.getByRole("status")).toHaveTextContent("90%");

    fireEvent.keyDown(window, { key: "0", ctrlKey: true });
    expect(invoke).toHaveBeenLastCalledWith("set_zoom_level", { scale: 1 });
    expect(screen.getByRole("status")).toHaveTextContent("100%");
  });

  it("restores stored zoom scale on mount", () => {
    window.localStorage.setItem("finance_desktop_zoom", "1.3");
    const invoke = vi.fn().mockResolvedValue(1.3);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopZoomController />);
    expect(invoke).toHaveBeenCalledWith("set_zoom_level", { scale: 1.3 });
  });
});
