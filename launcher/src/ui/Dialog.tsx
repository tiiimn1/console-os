import type { ReactNode } from "react";
import { HintBar, type Hint } from "./HintBar";
import "./Dialog.css";

interface Props {
  title: string;
  children: ReactNode;
  hints: Hint[];
  tone?: "normal" | "danger";
}

/** A centred panel over a dimmed screen. Input handling stays with the caller. */
export function Dialog({ title, children, hints, tone = "normal" }: Props) {
  return (
    <div className="dialog" role="dialog" aria-label={title}>
      <div className={`dialog__panel dialog__panel--${tone}`}>
        <h1>{title}</h1>
        {children}
      </div>
      <HintBar hints={hints} />
    </div>
  );
}

/** A progress bar; `value` from 0 to 1. */
export function ProgressBar({ value }: { value: number }) {
  return (
    <div className="progress" role="progressbar" aria-valuenow={Math.round(value * 100)}>
      <div className="progress__fill" style={{ transform: `scaleX(${Math.max(0, Math.min(value, 1))})` }} />
    </div>
  );
}
