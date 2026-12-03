import { playSound } from "../audio/sfx";
import type { GameExit } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { Dialog } from "./Dialog";

/** Shown when a game stopped with an error, with the end of its log. */
export function GameExitDialog({ exit, onClose }: { exit: GameExit; onClose: () => void }) {
  useActions(({ action }) => {
    if (action !== "confirm" && action !== "back" && action !== "home") return;
    playSound("back");
    onClose();
  });

  return (
    <Dialog title={`${exit.title} stopped`} tone="danger" hints={[{ key: "Enter", button: "south", label: "OK" }]}>
      <p>
        It ended with an error: {exit.reason}. Not every game runs in shadPS4 yet, and games need a GPU with Vulkan
        1.3.
      </p>
      {exit.logTail.length > 0 && <pre>{exit.logTail.join("\n")}</pre>}
      <p>Full log: {exit.logPath}</p>
    </Dialog>
  );
}
