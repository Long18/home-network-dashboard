import type { ReactNode } from "react";

interface Props {
  children: ReactNode;
  onClick?: () => void;
  /** The one action the screen is about. */
  strong?: boolean;
  danger?: boolean;
  small?: boolean;
  /** Sends the form around it. */
  submit?: boolean;
  /** Its own work is running. It keeps its place and its width, and cannot be pressed twice. */
  working?: boolean;
  /** Why it cannot be pressed right now. No reason means it can. */
  blocked?: string | false | null;
}

/** Every text button: rest, hover, press, focus, working and blocked. */
export function Button({ children, onClick, strong, danger, small, submit, working = false, blocked }: Props) {
  const off = working || Boolean(blocked);
  return (
    <button
      type={submit ? "submit" : "button"}
      className={["button", strong && "strong", danger && "danger", small && "small"].filter(Boolean).join(" ")}
      data-working={working}
      aria-busy={working}
      aria-disabled={off}
      title={blocked || undefined}
      onClick={(e) => {
        if (off) e.preventDefault();
        else onClick?.();
      }}
    >
      <span>{children}</span>
    </button>
  );
}
