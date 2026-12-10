import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import MenuList from "./MenuList.svelte";

it("opens into the larger space inside its scrolling container", async () => {
  const user = userEvent.setup();
  const container = document.createElement("div");
  container.style.overflowY = "auto";
  document.body.append(container);
  let containerHeight = 320;
  Object.defineProperty(container, "clientHeight", { get: () => containerHeight });
  const getRect = HTMLElement.prototype.getBoundingClientRect;
  const geometry = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this === container) return new DOMRect(0, 60, 320, containerHeight);
    if (this.id === "wizard-provider") return new DOMRect(0, 250, 200, 40);
    if (this.id === "wizard-provider-menu-listbox") return new DOMRect(0, 0, 200, 215);
    return getRect.call(this);
  });

  try {
    render(MenuList, {
      target: container,
      props: {
        label: "Provider",
        triggerId: "wizard-provider",
        value: "openai",
        options: [
          { value: "openai", label: "OpenAI" },
          { value: "gemini", label: "Gemini" },
        ],
        onSelect: vi.fn()
      }
    });
    await user.click(screen.getByRole("button", { name: "Provider" }));
    const menu = screen.getByRole("listbox", { name: "Provider" });
    await waitFor(() => expect(menu).toHaveClass("opens-upward"));
    expect(menu).toHaveStyle({ maxHeight: "182px" });

    containerHeight = 500;
    window.dispatchEvent(new Event("resize"));
    await waitFor(() => expect(menu).not.toHaveClass("opens-upward"));
    expect(menu.style.maxHeight).toBe("");
  } finally {
    geometry.mockRestore();
    container.remove();
  }
});

it("keeps the popup inside its pane when options need more width than the trigger", async () => {
  const user = userEvent.setup();
  const container = document.createElement("div");
  container.style.overflowX = "hidden";
  document.body.append(container);
  Object.defineProperty(container, "clientWidth", { value: 240 });
  const getRect = HTMLElement.prototype.getBoundingClientRect;
  const geometry = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this === container) return new DOMRect(150, 60, 240, 300);
    if (this.id === "microphone") return new DOMRect(168, 80, 98, 30);
    if (this.id === "microphone-menu-listbox") return new DOMRect(26, 118, 240, 80);
    return getRect.call(this);
  });

  try {
    render(MenuList, {
      target: container,
      props: {
        label: "Microphone",
        triggerId: "microphone",
        value: "default",
        options: [
          { value: "default", label: "System default" },
          { value: "usb", label: "HyperX QuadCast USB Microphone Analog Stereo" }
        ],
        onSelect: vi.fn()
      }
    });
    const trigger = screen.getByRole("button", { name: "Microphone" });
    expect(trigger).toHaveAccessibleDescription("System default");
    await user.click(trigger);
    const menu = screen.getByRole("listbox", { name: "Microphone" });
    expect(menu.style.getPropertyValue("--menu-available-width")).toBe("240px");
    expect(menu.style.getPropertyValue("--menu-offset")).toBe("124px");
    expect(screen.getByRole("option", { name: /HyperX QuadCast/ })).toBeVisible();
  } finally {
    geometry.mockRestore();
    container.remove();
  }
});

it("finds options by typing and only applies a change on selection", async () => {
  const user = userEvent.setup();
  const onSelect = vi.fn();
  render(MenuList, {
    props: {
      label: "Language",
      value: "auto",
      options: [
        { value: "auto", label: "Auto-detect" },
        { value: "ja-disabled", label: "Japanese (unavailable)", disabled: true },
        { value: "ja", label: "Japanese" },
        { value: "jv", label: "Javanese" }
      ],
      onSelect
    }
  });

  const trigger = screen.getByRole("button", { name: "Language" });
  await user.tab();
  expect(trigger).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(screen.getByRole("option", { name: "Auto-detect", selected: true })).toHaveFocus();
  await user.keyboard("jj");
  expect(screen.getByRole("option", { name: "Javanese" })).toHaveFocus();
  await user.keyboard("ap");
  expect(screen.getByRole("option", { name: "Japanese" })).toHaveFocus();
  expect(onSelect).not.toHaveBeenCalled();
  await user.keyboard("{Escape}{Enter}{Enter}");
  expect(onSelect).not.toHaveBeenCalled();
  expect(trigger).toHaveFocus();

  await user.keyboard("{Enter}jav{Enter}");
  expect(onSelect).toHaveBeenCalledExactlyOnceWith("jv");
  expect(trigger).toHaveFocus();
});
