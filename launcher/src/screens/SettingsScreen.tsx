import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import { getSystemInfo, getVulkanInfo, type Drive, type SystemInfo, type VulkanInfo } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
import { Icon, type IconName } from "../ui/Icon";
import { deviceKinds, describeDevice, GpuChooser } from "./GpuChooser";
import { LogsExport } from "./LogsExport";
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
  { id: "graphics", title: "Graphics card", icon: "display", text: "" },
  { id: "logs", title: "Logs", icon: "export", text: "" },
];

function LogsPane({ drives }: { drives: Drive[] }) {
  return (
    <>
      <p>
        Copy the logs of the last game runs, shadPS4's own log, the system log and hardware details to a USB drive,
        for example to attach them to a bug report.
      </p>
      <p className="settings__status">
        {drives.length
          ? `Press Select to copy them to ${drives[0].label}.`
          : "Plug in a USB drive to copy the logs to it."}
      </p>
    </>
  );
}

function GraphicsPane({ vulkan }: { vulkan: VulkanInfo | null }) {
  if (!vulkan) return <p>Checking the graphics cards ...</p>;
  const chosen = vulkan.devices.find((device) => device.id === vulkan.selected);
  return (
    <>
      <p>
        The graphics card games run on. Automatic lets shadPS4 choose; it prefers a dedicated GPU. If a game fails
        on one card, another may work. The launcher itself is not affected.
      </p>
      <dl className="facts">
        <div>
          <dt>Games run on</dt>
          <dd>{chosen ? chosen.name : `Automatic${vulkan.device ? ` (${vulkan.device.name})` : ""}`}</dd>
        </div>
        {vulkan.devices.map((device) => (
          <div key={device.id + device.name}>
            <dt>{device.id}</dt>
            <dd>
              {device.name} ({describeDevice(device)})
            </dd>
          </div>
        ))}
      </dl>
      <p className="settings__status">Press Select to choose.</p>
    </>
  );
}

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
    ["Graphics driver", info.graphicsDriver],
    ["Kernel GPU drivers", info.kernelGpuDrivers],
    ["Display GPU", info.displayGpu],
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

/** Browser preview only: `?section=graphics` starts on that section. */
function previewSection(): number {
  if (isTauri()) return 0;
  const id = new URLSearchParams(window.location.search).get("section");
  return Math.max(0, sections.findIndex((section) => section.id === id));
}

interface Props {
  drives: Drive[];
  onClose: () => void;
  /** The GPU for games changed, e.g. to update the home screen warning. */
  onGpuChanged: () => void;
}

export function SettingsScreen({ drives, onClose, onGpuChanged }: Props) {
  const [index, setIndex] = useState(previewSection);
  const [exporting, setExporting] = useState<Drive | null>(null);
  const [vulkan, setVulkan] = useState<VulkanInfo | null>(null);
  const [choosingGpu, setChoosingGpu] = useState(false);
  const indexRef = useRef(index);

  const loadVulkan = () =>
    getVulkanInfo().then(setVulkan, (reason) => console.warn("vulkan info unavailable", reason));
  useEffect(() => {
    void loadVulkan();
  }, []);

  useActions(({ action }) => {
    if (action === "confirm" && sections[indexRef.current].id === "graphics") {
      if (vulkan) {
        playSound("confirm");
        setChoosingGpu(true);
      }
      return;
    }
    if (action === "confirm") {
      if (sections[indexRef.current].id === "logs" && drives.length) {
        playSound("confirm");
        setExporting(drives[0]);
      }
      return;
    }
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
        {section.id === "system" ? (
          <SystemInfoPane />
        ) : section.id === "graphics" ? (
          <GraphicsPane vulkan={vulkan} />
        ) : section.id === "logs" ? (
          <LogsPane drives={drives} />
        ) : (
          <p>{section.text}</p>
        )}
      </section>
      {!exporting && !choosingGpu && (
        <HintBar
          hints={
            section.id === "graphics"
              ? [
                  { key: "Enter", button: "south", label: "Choose" },
                  { key: "Esc", button: "east", label: "Back" },
                ]
              : section.id === "logs" && drives.length
              ? [
                  { key: "Enter", button: "south", label: "Copy logs" },
                  { key: "Esc", button: "east", label: "Back" },
                ]
              : [{ key: "Esc", button: "east", label: "Back" }]
          }
        />
      )}
      {exporting && <LogsExport drive={exporting} onClose={() => setExporting(null)} />}
      {choosingGpu && vulkan && (
        <GpuChooser
          vulkan={vulkan}
          onClose={(changed) => {
            setChoosingGpu(false);
            if (changed) {
              void loadVulkan();
              onGpuChanged();
            }
          }}
        />
      )}
    </main>
  );
}
