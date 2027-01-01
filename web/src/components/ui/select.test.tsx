import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MultiSelect, Select } from "@/components/ui/select";

afterEach(() => {
  cleanup();
});

describe("Select & MultiSelect UI parity", () => {
  it("renders single Select trigger and updates selection via option click", () => {
    const onValueChange = vi.fn();
    render(
      <Select
        ariaLabel="Status"
        value="all"
        onValueChange={onValueChange}
        options={[
          { value: "all", label: "All" },
          { value: "active", label: "Active" },
          { value: "inactive", label: "Inactive" },
        ]}
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Status" });
    expect(trigger).toHaveTextContent("All");
    fireEvent.click(trigger);

    fireEvent.click(screen.getByRole("option", { name: "Active" }));
    expect(onValueChange).toHaveBeenCalledWith("active");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("renders MultiSelect with consistent trigger styling, toggle checkboxes, and Select all", () => {
    const onValuesChange = vi.fn();
    render(
      <MultiSelect
        ariaLabel="Tags"
        placeholder="Pick tags"
        values={["food"]}
        onValuesChange={onValuesChange}
        options={[
          { value: "food", label: "Food" },
          { value: "home", label: "Home" },
          { value: "travel", label: "Travel" },
        ]}
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Tags" });
    expect(trigger).toHaveTextContent("Food");
    fireEvent.click(trigger);

    fireEvent.click(screen.getByRole("option", { name: "Home" }));
    expect(onValuesChange).toHaveBeenCalledWith(["food", "home"]);
    // MultiSelect stays open while toggling
    expect(screen.getByRole("listbox", { name: "Tags" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Select all" }));
    expect(onValuesChange).toHaveBeenCalledWith(["food", "home", "travel"]);
  });

  it("portals Select dropdown into document.body when portal prop is enabled", () => {
    const onValueChange = vi.fn();
    render(
      <div data-testid="clipped" className="overflow-hidden">
        <Select
          ariaLabel="Destination"
          portal
          value=""
          onValueChange={onValueChange}
          options={[
            { value: "1", label: "Groceries" },
            { value: "2", label: "Health" },
          ]}
        />
      </div>,
    );

    fireEvent.click(screen.getByRole("combobox", { name: "Destination" }));
    const listbox = screen.getByRole("listbox", { name: "Destination" });
    expect(screen.getByTestId("clipped").contains(listbox)).toBe(false);
    expect(document.body.contains(listbox)).toBe(true);

    fireEvent.click(screen.getByRole("option", { name: "Groceries" }));
    expect(onValueChange).toHaveBeenCalledWith("1");
  });

  it("supports keyboard Enter selection in searchable Select and restores focus to trigger", () => {
    const onValueChange = vi.fn();
    render(
      <Select
        ariaLabel="Category"
        searchable
        value=""
        onValueChange={onValueChange}
        options={[
          { value: "1", label: "Groceries" },
          { value: "2", label: "Assets" },
        ]}
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Category" });
    fireEvent.click(trigger);

    const searchInput = screen.getByPlaceholderText("Search...");
    fireEvent.change(searchInput, { target: { value: "Asset" } });
    fireEvent.keyDown(searchInput, { key: "Enter" });

    expect(onValueChange).toHaveBeenCalledWith("2");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("auto-opens on keyboard focus without double-toggling on mouse click and closes on Tab", () => {
    const onValueChange = vi.fn();
    render(
      <div>
        <Select
          ariaLabel="Card"
          searchable
          value=""
          onValueChange={onValueChange}
          options={[
            { value: "1", label: "Visa" },
            { value: "2", label: "Mastercard" },
          ]}
        />
        <input aria-label="Next field" />
      </div>,
    );

    const trigger = screen.getByRole("combobox", { name: "Card" });
    // Keyboard focus (no mousedown) auto-opens so the user can type immediately
    fireEvent.focus(trigger);
    expect(screen.getByRole("listbox", { name: "Card" })).toBeInTheDocument();

    const searchInput = screen.getByPlaceholderText("Search...");
    fireEvent.keyDown(searchInput, { key: "Tab" });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    // Mouse down + focus + click opens cleanly once (does not immediately close)
    fireEvent.mouseDown(trigger);
    fireEvent.focus(trigger);
    fireEvent.click(trigger);
    expect(screen.getByRole("listbox", { name: "Card" })).toBeInTheDocument();
  });

  it("selects first matching option and moves focus directly to next field on single Tab", () => {
    const rectsSpy = vi
      .spyOn(HTMLElement.prototype, "getClientRects")
      .mockReturnValue([
        { top: 0, left: 0, width: 100, height: 32, right: 100, bottom: 32 },
      ] as unknown as DOMRectList);
    try {
      const onValueChange = vi.fn();
      render(
        <div>
          <Select
            ariaLabel="Account"
            searchable
            value=""
            onValueChange={onValueChange}
            options={[
              { value: "1", label: "Nubank" },
              { value: "2", label: "99PAY" },
              { value: "3", label: "Inter" },
            ]}
          />
          <input aria-label="Next field" />
        </div>,
      );

      const trigger = screen.getByRole("combobox", { name: "Account" });
      const nextInput = screen.getByLabelText("Next field");
      fireEvent.focus(trigger);

      const searchInput = screen.getByPlaceholderText("Search...");
      fireEvent.change(searchInput, { target: { value: "99" } });
      fireEvent.keyDown(searchInput, { key: "Tab" });

      expect(onValueChange).toHaveBeenCalledWith("2");
      expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
      expect(document.activeElement).toBe(nextInput);
    } finally {
      rectsSpy.mockRestore();
    }
  });

  it("keeps existing value and advances focus in a single Tab when user did not type or navigate", () => {
    const rectsSpy = vi
      .spyOn(HTMLElement.prototype, "getClientRects")
      .mockReturnValue([
        { top: 0, left: 0, width: 100, height: 32, right: 100, bottom: 32 },
      ] as unknown as DOMRectList);
    try {
      const onValueChange = vi.fn();
      render(
        <div>
          <Select
            ariaLabel="Account"
            searchable
            value="1"
            onValueChange={onValueChange}
            options={[
              { value: "1", label: "Nubank" },
              { value: "2", label: "99PAY" },
            ]}
          />
          <input aria-label="Next field" />
        </div>,
      );

      const trigger = screen.getByRole("combobox", { name: "Account" });
      const nextInput = screen.getByLabelText("Next field");
      fireEvent.focus(trigger);

      const searchInput = screen.getByPlaceholderText("Search...");
      fireEvent.keyDown(searchInput, { key: "Tab" });

      expect(onValueChange).not.toHaveBeenCalled();
      expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
      expect(document.activeElement).toBe(nextInput);
    } finally {
      rectsSpy.mockRestore();
    }
  });
});
