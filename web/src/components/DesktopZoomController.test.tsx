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
    fireEvent.keyDown(window, { key: "F11" });
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("toggles fullscreen on plain F11 inside Tauri and ignores repeat or modified presses", () => {
    const invoke = vi.fn().mockResolvedValue(true);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopZoomController />);

    fireEvent.keyDown(window, { key: "F11" });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenLastCalledWith("toggle_fullscreen");

    fireEvent.keyDown(window, { key: "F11", repeat: true });
    fireEvent.keyDown(window, { key: "F11", ctrlKey: true });
    expect(invoke).toHaveBeenCalledTimes(1);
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

  it("exits fullscreen on Escape when no input or dialog is active", () => {
    const invoke = vi.fn().mockResolvedValue(true);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopZoomController />);

    fireEvent.keyDown(window, { key: "Escape" });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenLastCalledWith("exit_fullscreen");

    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    document.body.appendChild(dialog);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(invoke).toHaveBeenCalledTimes(1);
    dialog.remove();

    const input = document.createElement("input");
    document.body.appendChild(input);
    input.focus();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(invoke).toHaveBeenCalledTimes(1);
    input.remove();
  });

  it("handles Ctrl+Q quit and Meta+ArrowUp maximize", () => {
    const invoke = vi.fn().mockResolvedValue(true);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };

    render(<DesktopZoomController />);

    fireEvent.keyDown(window, { key: "ArrowUp", metaKey: true });
    expect(invoke).toHaveBeenLastCalledWith("toggle_maximize");

    fireEvent.keyDown(window, { key: "q", ctrlKey: true });
    expect(invoke).toHaveBeenLastCalledWith("quit_app");
  });

  it("navigates history on Alt+ArrowLeft and Alt+ArrowRight", () => {
    const invoke = vi.fn().mockResolvedValue(true);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };
    const backSpy = vi.spyOn(window.history, "back").mockImplementation(() => {});
    const forwardSpy = vi.spyOn(window.history, "forward").mockImplementation(() => {});

    render(<DesktopZoomController />);

    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    expect(backSpy).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: "ArrowRight", altKey: true });
    expect(forwardSpy).toHaveBeenCalledTimes(1);
  });
});
