import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isAction, type InputEvent } from "./actions";

/** Controller input, read by the Rust backend. Does nothing in a browser. */
export function attachBackendInput(emit: (event: InputEvent) => void): () => void {
  if (!isTauri()) return () => {};
  const unlisten = listen<InputEvent>("input-action", ({ payload }) => {
    if (isAction(payload.action)) emit(payload);
  });
  return () => void unlisten.then((stop) => stop());
}
