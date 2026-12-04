import { useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import { exportLogs, type Drive } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { Dialog } from "../ui/Dialog";

type Stage =
  | { kind: "confirm" }
  | { kind: "busy" }
  | { kind: "done"; folder: string }
  | { kind: "failed"; message: string };

const ok = { key: "Enter", button: "south", label: "OK" } as const;

/** Confirm, copy, report. Takes the input while it is shown. */
export function LogsExport({ drive, onClose }: { drive: Drive; onClose: () => void }) {
  const [stage, setStage] = useState<Stage>({ kind: "confirm" });
  const stageRef = useRef(stage);
  stageRef.current = stage;

  useActions(({ action }) => {
    const current = stageRef.current;
    if (current.kind === "busy") return;
    const leave = action === "back" || action === "home";
    if (current.kind === "confirm" && action === "confirm") {
      playSound("confirm");
      setStage({ kind: "busy" });
      exportLogs(drive).then(
        (folder) => setStage({ kind: "done", folder }),
        (error) => setStage({ kind: "failed", message: error instanceof Error ? error.message : String(error) }),
      );
    } else if (leave || (current.kind !== "confirm" && action === "confirm")) {
      playSound("back");
      onClose();
    }
  });

  switch (stage.kind) {
    case "confirm":
      return (
        <Dialog
          title="Copy logs to USB"
          hints={[{ ...ok, label: "Copy" }, { key: "Esc", button: "east", label: "Cancel" }]}
        >
          <p>
            Copy the game logs, shadPS4's log, the system log and hardware details to <strong>{drive.label}</strong>?
          </p>
          <p>A new folder is written to the drive. Nothing else on it is changed.</p>
        </Dialog>
      );
    case "busy":
      return (
        <Dialog title="Copying logs ..." hints={[]}>
          <p>Do not unplug {drive.label}.</p>
        </Dialog>
      );
    case "done":
      return (
        <Dialog title="Logs copied" hints={[ok]}>
          <p>
            The logs are in the folder <strong>{stage.folder}</strong> on {drive.label}. You can unplug the drive now.
          </p>
        </Dialog>
      );
    case "failed":
      return (
        <Dialog title="Copying the logs failed" tone="danger" hints={[ok]}>
          <p>{stage.message}</p>
        </Dialog>
      );
  }
}
