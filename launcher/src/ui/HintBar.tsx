import { Icon } from "./Icon";
import "./HintBar.css";

/** Controller buttons are named by position, never by a vendor's symbols. */
export type Button = "south" | "east" | "start";

export interface Hint {
  key: string;
  button: Button;
  label: string;
}

function ButtonMark({ button }: { button: Button }) {
  if (button === "start") return <Icon name="menu" />;
  return (
    <span className={`face face--${button}`} aria-label={`${button} button`}>
      <i className="face__north" />
      <i className="face__west" />
      <i className="face__east" />
      <i className="face__south" />
    </span>
  );
}

export function HintBar({ hints }: { hints: Hint[] }) {
  return (
    <footer className="hints">
      {hints.map((hint) => (
        <span className="hints__item" key={hint.label}>
          <kbd>{hint.key}</kbd>
          <ButtonMark button={hint.button} />
          {hint.label}
        </span>
      ))}
    </footer>
  );
}
