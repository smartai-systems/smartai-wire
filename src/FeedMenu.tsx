import { useEffect, useLayoutEffect, useRef } from "react";
export type MenuAnchor = {
  id: number;
  x: number;
  y: number;
  trigger: HTMLButtonElement;
};
type Action = { label: string; run: () => void; disabled?: boolean };
export function FeedMenu({
  anchor,
  name,
  actions,
  onClose,
}: {
  anchor: MenuAnchor;
  name: string;
  actions: Action[];
  onClose: () => void;
}) {
  const menu = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = menu.current!;
    el.style.left =
      Math.max(6, Math.min(anchor.x, innerWidth - el.offsetWidth - 6)) + "px";
    el.style.top =
      Math.max(6, Math.min(anchor.y, innerHeight - el.offsetHeight - 6)) + "px";
    el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  }, [anchor]);
  useEffect(() => {
    const outside = (e: PointerEvent) => {
      if (!menu.current?.contains(e.target as Node)) onClose();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("resize", onClose);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);
  return (
    <div
      className="feedMenu"
      ref={menu}
      role="menu"
      aria-label={name + " actions"}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        const buttons = Array.from(
          menu.current!.querySelectorAll<HTMLButtonElement>(
            "button:not(:disabled)",
          ),
        );
        const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
        if (e.key === "Escape" || e.key === "Tab") {
          if (e.key === "Escape") e.preventDefault();
          anchor.trigger.focus();
          onClose();
          return;
        }
        const next =
          e.key === "ArrowDown"
            ? (i + 1) % buttons.length
            : e.key === "ArrowUp"
              ? (i - 1 + buttons.length) % buttons.length
              : e.key === "Home"
                ? 0
                : e.key === "End"
                  ? buttons.length - 1
                  : null;
        if (next !== null) {
          e.preventDefault();
          buttons[next]?.focus();
        }
      }}
    >
      <div className="feedMenuName">{name}</div>
      {actions.map((a) => (
        <button
          type="button"
          role="menuitem"
          tabIndex={-1}
          key={a.label}
          disabled={a.disabled}
          onClick={() => {
            anchor.trigger.focus();
            onClose();
            a.run();
          }}
        >
          {a.label}
        </button>
      ))}
    </div>
  );
}
