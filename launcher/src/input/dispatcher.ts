import { isDirection, type InputEvent } from "./actions";

export type ActionHandler = (event: InputEvent) => void;

/**
 * A stack of focus scopes. Only the most recently pushed handler receives
 * input, so an overlay takes over from the screen below without either of them
 * knowing about the other.
 */
export class Dispatcher {
  private stack: { handler: ActionHandler }[] = [];

  push(handler: ActionHandler): () => void {
    const entry = { handler };
    this.stack.push(entry);
    return () => {
      this.stack = this.stack.filter((other) => other !== entry);
    };
  }

  dispatch(event: InputEvent): void {
    // Holding a button moves the focus, but never confirms or goes back twice.
    if (event.repeat && !isDirection(event.action)) return;
    this.stack[this.stack.length - 1]?.handler(event);
  }
}
