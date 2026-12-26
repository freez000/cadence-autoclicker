import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { JsonCodeEditor } from "../components/ui/JsonCodeEditor";

function buildLargeProfileJson(): string {
  const steps = Array.from({ length: 40 }, (_, i) => ({
    id: `step-${i}`,
    type: i % 2 === 0 ? "key_tap" : "mouse_click",
    label: `K${i}`,
    enabled: i % 3 !== 0,
    repeat: (i % 4) + 1,
    delay_after_ms: 45 + i,
    dwell_ms: 22,
    extra: "abcdefghijklmnopqrstuvwxyz0123456789".repeat(12),
  }));
  return JSON.stringify(
    {
      id: "profile-large",
      name: "Large test profile",
      active: true,
      note: null,
      count: 42,
      macros: [{ id: "m1", name: "Macro 1", steps }],
    },
    null,
    2
  );
}

describe("JsonCodeEditor", () => {
  it("virtualizes view mode without mounting a textarea and limits span count", () => {
    const sample = buildLargeProfileJson();
    expect(sample.length).toBeGreaterThan(20_000);
    expect(sample.split("\n").length).toBeGreaterThan(350);

    const { container } = render(
      <JsonCodeEditor value={sample} onChange={() => {}} ariaLabel="Large JSON" />
    );

    expect(container.querySelector("textarea")).toBeNull();
    const spans = container.querySelectorAll(".json-editor-highlight span");
    expect(spans.length).toBeGreaterThan(0);
    expect(spans.length).toBeLessThan(250);
    expect(container.querySelector(".json-tok-key")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-string")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-number")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-bool")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-punct")).toBeInTheDocument();
  });

  it("mounts textarea lazily on click, propagates changes, and unmounts on blur", () => {
    const sample = '{\n  "name": "Demo",\n  "cps": 12\n}';
    const onChange = vi.fn();
    const { container } = render(
      <JsonCodeEditor value={sample} onChange={onChange} ariaLabel="Profile JSON editor" />
    );

    expect(container.querySelector("textarea")).toBeNull();
    const viewer = screen.getByLabelText("Profile JSON editor");
    fireEvent.click(viewer);

    const ta = container.querySelector("textarea");
    expect(ta).not.toBeNull();
    expect(ta!.value).toBe(sample);

    fireEvent.change(ta!, { target: { value: '{"name":"Updated"}' } });
    expect(onChange).toHaveBeenCalledWith('{"name":"Updated"}');

    fireEvent.blur(ta!);
    expect(container.querySelector("textarea")).toBeNull();
  });

  it("updates virtualized window and renders later lines on scroll", () => {
    const sample = buildLargeProfileJson();
    const { container } = render(
      <JsonCodeEditor value={sample} onChange={() => {}} ariaLabel="Scroll JSON" />
    );

    const pre = container.querySelector(".json-editor-highlight") as HTMLPreElement;
    const winBefore = container.querySelector(".json-editor-window") as HTMLDivElement;
    expect(winBefore.style.transform).toBe("translateY(0px)");
    expect(pre.textContent).not.toContain("step-30");

    Object.defineProperty(pre, "scrollTop", { value: 5400, writable: true, configurable: true });
    fireEvent.scroll(pre);

    const winAfter = container.querySelector(".json-editor-window") as HTMLElement;
    expect(winAfter.style.transform).not.toBe("translateY(0px)");
    expect(pre.textContent).toContain("step-30");
    expect(container.querySelector(".json-tok-key")).toBeInTheDocument();
  });

  it("renders placeholder when empty, resets window on shrink, and respects modifier guard on keydown", () => {
    const sample = buildLargeProfileJson();
    const { container, rerender } = render(
      <JsonCodeEditor
        value={sample}
        onChange={() => {}}
        ariaLabel="Shrink JSON"
        placeholder="Paste JSON here"
      />
    );

    const pre = container.querySelector(".json-editor-highlight") as HTMLPreElement;
    Object.defineProperty(pre, "scrollTop", { value: 5400, writable: true, configurable: true });
    fireEvent.scroll(pre);
    expect(pre.textContent).toContain("step-30");

    // Shrinking to a short JSON must show the beginning instead of only the last line.
    const small = '{\n  "first": 1,\n  "second": 2\n}';
    rerender(
      <JsonCodeEditor
        value={small}
        onChange={() => {}}
        ariaLabel="Shrink JSON"
        placeholder="Paste JSON here"
      />
    );
    expect(pre.textContent).toContain('"first"');
    expect(pre.textContent).toContain('"second"');
    expect((container.querySelector(".json-editor-window") as HTMLElement).style.transform).toBe(
      "translateY(0px)"
    );

    // Alt+Space must NOT enter edit mode; plain Enter must.
    fireEvent.keyDown(pre, { key: " ", altKey: true });
    expect(container.querySelector("textarea")).toBeNull();
    fireEvent.keyDown(pre, { key: "Enter" });
    expect(container.querySelector("textarea")).not.toBeNull();
    fireEvent.blur(container.querySelector("textarea")!);

    // Empty value renders placeholder.
    rerender(
      <JsonCodeEditor
        value=""
        onChange={() => {}}
        ariaLabel="Shrink JSON"
        placeholder="Paste JSON here"
      />
    );
    expect(screen.getByText("Paste JSON here")).toBeInTheDocument();
  });
});
