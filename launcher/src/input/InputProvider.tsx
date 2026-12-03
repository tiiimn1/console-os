import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Dispatcher, type ActionHandler } from "./dispatcher";
import { attachKeyboard } from "./keyboard";
import { attachBackendInput } from "./tauri";

const InputContext = createContext<Dispatcher | null>(null);

export function InputProvider({ children }: { children: ReactNode }) {
  const [dispatcher] = useState(() => new Dispatcher());

  useEffect(() => {
    const emit = dispatcher.dispatch.bind(dispatcher);
    const detachKeyboard = attachKeyboard(window, emit);
    const detachBackend = attachBackendInput(emit);
    return () => {
      detachKeyboard();
      detachBackend();
    };
  }, [dispatcher]);

  return <InputContext.Provider value={dispatcher}>{children}</InputContext.Provider>;
}

/** Receive actions while `active` is true and no later scope has taken over. */
export function useActions(handler: ActionHandler, active = true): void {
  const dispatcher = useContext(InputContext);
  if (!dispatcher) throw new Error("useActions needs an InputProvider");

  const latest = useRef(handler);
  latest.current = handler;

  useEffect(() => {
    if (!active) return;
    return dispatcher.push((event) => latest.current(event));
  }, [dispatcher, active]);
}
