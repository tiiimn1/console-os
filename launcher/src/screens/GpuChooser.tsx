import { useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import { setGameGpu, type VulkanDevice, type VulkanInfo } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { Dialog } from "../ui/Dialog";
import "./GpuChooser.css";

export const deviceKinds: Record<string, string> = {
  discrete: "dedicated GPU",
  integrated: "integrated GPU",
  virtual: "virtual GPU",
  cpu: "software, CPU",
};

export function describeDevice(device: VulkanDevice): string {
  return `${deviceKinds[device.kind] ?? "other"}, ${device.driver}, Vulkan ${device.apiVersion}`;
}

/** Pick the GPU games run on. `onClose(changed)`. */
export function GpuChooser({ vulkan, onClose }: { vulkan: VulkanInfo; onClose: (changed: boolean) => void }) {
  const options: (VulkanDevice | null)[] = [null, ...vulkan.devices];
  const start = Math.max(0, options.findIndex((option) => (option?.id ?? null) === vulkan.selected));
  const [index, setIndex] = useState(start);
  const [error, setError] = useState("");
  const indexRef = useRef(index);

  useActions(({ action }) => {
    if (action === "back" || action === "home") {
      playSound("back");
      onClose(false);
    } else if (action === "confirm") {
      playSound("confirm");
      setGameGpu(options[indexRef.current]?.id ?? null).then(
        () => onClose(true),
        (reason) => setError(String(reason)),
      );
    } else if (action === "up" || action === "down") {
      const next = Math.max(0, Math.min(indexRef.current + (action === "up" ? -1 : 1), options.length - 1));
      if (next === indexRef.current) return;
      indexRef.current = next;
      setIndex(next);
      playSound("move");
    }
  });

  return (
    <Dialog
      title="Graphics card for games"
      hints={[
        { key: "Enter", button: "south", label: "Choose" },
        { key: "Esc", button: "east", label: "Cancel" },
      ]}
    >
      <ul className="gpu-options">
        {options.map((option, i) => (
          <li className={i === index ? "gpu-option gpu-option--focused" : "gpu-option"} key={option?.id ?? "auto"}>
            <span className="gpu-option__name">
              {option ? option.name : "Automatic"}
              {(option?.id ?? null) === vulkan.selected && <span className="gpu-option__current">current</span>}
            </span>
            <span className="gpu-option__detail">
              {option ? describeDevice(option) : "shadPS4 chooses; it prefers a dedicated GPU"}
            </span>
          </li>
        ))}
      </ul>
      {error && <p className="gpu-options__error">{error}</p>}
    </Dialog>
  );
}
