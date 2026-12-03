import { useEffect, useState } from "react";
import { getGames, getSystemInfo, getVulkanInfo } from "./backend/api";
import type { HomeFunction } from "./screens/homeModel";
import { HomeScreen } from "./screens/HomeScreen";
import { LibraryScreen } from "./screens/LibraryScreen";
import { PowerMenu } from "./screens/PowerMenu";
import { SettingsScreen } from "./screens/SettingsScreen";
import { Background } from "./ui/Background";
import { StatusBar } from "./ui/StatusBar";

export function App() {
  const [open, setOpen] = useState<HomeFunction | null>(null);
  const [still, setStill] = useState(false);
  const [games] = useState(getGames);
  const [gpuWarning, setGpuWarning] = useState<string | null>(null);
  const close = () => setOpen(null);
  const homeVisible = open === null || open === "power";

  useEffect(() => {
    // Without GPU rendering a moving background costs too much CPU.
    getSystemInfo().then(
      (info) => setStill(!info.gpuRendering),
      (error) => console.warn("system info unavailable", error),
    );
    getVulkanInfo().then(
      (info) => setGpuWarning(info.problem),
      (error) => console.warn("vulkan info unavailable", error),
    );
  }, []);

  return (
    <>
      <Background still={still} />
      {/* Stays mounted so that the focus position survives other screens. */}
      <HomeScreen games={games} active={homeVisible} onOpen={setOpen} warning={gpuWarning} />
      {open === "settings" && <SettingsScreen onClose={close} />}
      {open === "library" && <LibraryScreen games={games} onClose={close} />}
      <StatusBar />
      {open === "power" && <PowerMenu onClose={close} />}
    </>
  );
}
