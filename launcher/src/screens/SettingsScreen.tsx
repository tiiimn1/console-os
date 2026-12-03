import { useEffect, useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import { getSystemInfo, getVulkanInfo, type SystemInfo, type VulkanInfo } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
import { Icon, type IconName } from "../ui/Icon";
import "./SettingsScreen.css";

interface Section {
  id: string;
  title: string;
  icon: IconName;
  text: string;
}

const sections: Section[] = [
  { id: "display", title: "Display", icon: "display", text: "Resolution and refresh rate settings will appear here." },
  { id: "sound", title: "Sound", icon: "sound", text: "Volume and audio output selection will appear here." },
  { id: "network", title: "Network", icon: "network", text: "Wired and Wi-Fi setup will appear here." },
  { id: "controllers", title: "Controllers", icon: "controller", text: "Controller pairing will appear here. USB controllers work already." },
  { id: "system", title: "System info", icon: "info", text: "" },
];

const deviceKinds: Record<string, string> = {
  discrete: "dedicated GPU",
  integrated: "integrated GPU",
  virtual: "virtual GPU",
  cpu: "software, CPU",
};

function gpuRows(vulkan: VulkanInfo | null): [string, string][] {
  if (!vulkan) return [["GPU", "Checking ..."]];
  const device = vulkan.device;
  if (!device) return [["GPU", "No Vulkan driver found"]];
  return [
    ["GPU", `${device.name} (${deviceKinds[device.kind] ?? "other"})`],
    ["Driver", device.driverInfo && device.driverInfo !== device.driver ? `${device.driver}, ${device.driverInfo}` : device.driver],
    ["Vulkan", vulkan.ready ? device.apiVersion : `${device.apiVersion}, games need a GPU with 1.3`],
  ];
}

function SystemInfoPane() {
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [vulkan, setVulkan] = useState<VulkanInfo | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    getSystemInfo().then(setInfo, (reason) => setError(String(reason)));
    getVulkanInfo().then(setVulkan, (reason) => console.warn("vulkan info unavailable", reason));
  }, []);

  if (error) return <p>{error}</p>;
  if (!info) return null;

  const rows: [string, string][] = [
    ["Version", info.version],
    ["Operating system", info.os],
    ["Kernel", info.kernel],
    ["Hostname", info.hostname],
    ["Processor", info.cpu],
    ["Memory", info.memory],
    ["Launcher rendering", info.gpuRendering ? "GPU" : "Software"],
    ...gpuRows(vulkan),
  ];
  return (
    <dl className="facts">
      {rows.map(([name, value]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

export function SettingsScreen({ onClose }: { onClose: () => void }) {
  const [index, setIndex] = useState(0);
  const indexRef = useRef(index);

  useActions(({ action }) => {
    if (action === "back" || action === "home" || action === "left") {
      playSound("back");
      onClose();
      return;
    }
    const step = action === "up" ? -1 : action === "down" ? 1 : 0;
    const next = Math.max(0, Math.min(indexRef.current + step, sections.length - 1));
    if (next === indexRef.current) return;
    indexRef.current = next;
    setIndex(next);
    playSound("move");
  });

  const section = sections[index];

  return (
    <main className="screen settings">
      <h1 className="screen__title">Settings</h1>
      <ul className="settings__list">
        {sections.map((entry, i) => (
          <li className={i === index ? "settings__item settings__item--focused" : "settings__item"} key={entry.id}>
            <Icon name={entry.icon} />
            {entry.title}
          </li>
        ))}
      </ul>
      <section className="settings__pane" key={section.id}>
        <h2>{section.title}</h2>
        {section.id === "system" ? <SystemInfoPane /> : <p>{section.text}</p>}
      </section>
      <HintBar hints={[{ key: "Esc", button: "east", label: "Back" }]} />
    </main>
  );
}
