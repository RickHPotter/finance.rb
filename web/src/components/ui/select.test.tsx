import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { MultiSelect, Select } from "@/components/ui/select";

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
});
