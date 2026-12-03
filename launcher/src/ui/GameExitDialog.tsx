import { playSound } from "../audio/sfx";
import type { GameExit } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { Dialog } from "./Dialog";
import { criticalLines } from "./logLines";

/** Shown when a game stopped with an error, with the end of its log. */
export function GameExitDialog({ exit, onClose }: { exit: GameExit; onClose: () => void }) {
  const critical = criticalLines(exit.logTail);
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
      {critical.length > 0 && <pre className="dialog__critical">{critical.join("\n")}</pre>}
      {exit.logTail.length > 0 && (
        // Bottom-aligned: when the lines do not fit, the oldest are cut off.
        <div className="dialog__log">
          {exit.logTail.map((line, index) => (
            <span key={index}>{line}</span>
          ))}
        </div>
      )}
      <p>Full log: {exit.logPath}</p>
    </Dialog>
  );
}
