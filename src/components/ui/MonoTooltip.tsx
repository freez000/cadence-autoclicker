import type { ReactNode } from "react";

interface MonoTooltipProps {
  text: string;
  children: ReactNode;
  placement?: "top" | "bottom";
}

export function MonoTooltip({ text, children, placement = "top" }: MonoTooltipProps) {
  if (!text) return <>{children}</>;
  return (
    <span className="mono-tooltip-host" data-placement={placement}>
      {children}
      <span className="mono-tooltip" role="tooltip">
        {text}
      </span>
    </span>
  );
}
