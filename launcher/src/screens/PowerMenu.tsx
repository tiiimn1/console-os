import { useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import { runPowerAction, type PowerAction } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
import { Icon, type IconName } from "../ui/Icon";
import "./PowerMenu.css";

interface Entry {
  id: PowerAction | "close";
  title: string;
  icon: IconName;
}

const entries: Entry[] = [
  { id: "shutdown", title: "Shut down", icon: "power" },
  { id: "restart", title: "Restart", icon: "restart" },
  { id: "close", title: "Back to home", icon: "home" },
];

export function PowerMenu({ onClose }: { onClose: () => void }) {
  // Start on the harmless entry: a double press must not turn the console off.
  const [index, setIndex] = useState(entries.length - 1);
  const [message, setMessage] = useState("");
  const indexRef = useRef(index);

  useActions(({ action }) => {
    const entry = entries[indexRef.current];
    if (action === "back" || action === "home" || (action === "confirm" && entry.id === "close")) {
      playSound("back");
      onClose();
      return;
    }
    if (action === "confirm" && entry.id !== "close") {
      playSound("confirm");
      setMessage(entry.id === "shutdown" ? "Shutting down..." : "Restarting...");
      runPowerAction(entry.id).catch((error) => setMessage(error instanceof Error ? error.message : String(error)));
      return;
    }
    const step = action === "up" ? -1 : action === "down" ? 1 : 0;
    const next = Math.max(0, Math.min(indexRef.current + step, entries.length - 1));
    if (next === indexRef.current) return;
    indexRef.current = next;
    setIndex(next);
    setMessage("");
    playSound("move");
  });

  return (
    <div className="power" role="dialog" aria-label="Power">
      <div className="power__panel">
        <h1>Power</h1>
        <ul>
          {entries.map((entry, i) => {
            const classes = ["power__item"];
            if (i === index) classes.push("power__item--focused");
            if (entry.id === "shutdown") classes.push("power__item--danger");
            return (
              <li className={classes.join(" ")} key={entry.id}>
                <Icon name={entry.icon} />
                {entry.title}
              </li>
            );
          })}
        </ul>
        <p role="status">{message}</p>
      </div>
      <HintBar
        hints={[
          { key: "Enter", button: "south", label: "Select" },
          { key: "Esc", button: "east", label: "Back" },
        ]}
      />
    </div>
  );
}
