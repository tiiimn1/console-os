/**
 * Everything the UI asks of the system. In a plain browser (`npm run dev`)
 * there is no backend, so each call has a harmless stand-in.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { demoGames } from "./demo";

export interface Game {
  /** The folder name under ~/games. */
  id: string;
  title: string;
  titleId?: string | null;
  /** Tile image URL (icon0.png); a generated tile is shown without one. */
  icon?: string | null;
  /** Background image URL (pic1.png) while the game is focused. */
  background?: string | null;
}

export interface SystemInfo {
  version: string;
  os: string;
  kernel: string;
  hostname: string;
  cpu: string;
  memory: string;
  gpuRendering: boolean;
}

export interface Status {
  network: boolean;
  controllers: number;
}

export interface VulkanDevice {
  name: string;
  /** "discrete", "integrated", "virtual", "cpu" or "other". */
  kind: string;
  driver: string;
  driverInfo: string;
  apiVersion: string;
}

export interface VulkanInfo {
  device: VulkanDevice | null;
  /** A GPU with Vulkan 1.3 or newer: games can run. */
  ready: boolean;
  /** Why games cannot run, shown on the home screen. */
  problem: string | null;
}

export type PowerAction = "shutdown" | "restart";

/** The game folders in ~/games. In the browser preview, `?demo` fills the row. */
export async function getGames(): Promise<Game[]> {
  if (isTauri()) return invoke<Game[]>("games");
  return new URLSearchParams(window.location.search).has("demo") ? demoGames : [];
}

export async function getSystemInfo(): Promise<SystemInfo> {
  if (isTauri()) return invoke<SystemInfo>("system_info");
  return {
    version: "dev",
    os: "Browser preview",
    kernel: "-",
    hostname: "-",
    cpu: `${navigator.hardwareConcurrency} threads`,
    memory: "-",
    gpuRendering: true,
  };
}

export async function getVulkanInfo(): Promise<VulkanInfo> {
  if (isTauri()) return invoke<VulkanInfo>("vulkan_info");
  if (new URLSearchParams(window.location.search).has("novulkan")) {
    return { device: null, ready: false, problem: "Browser preview: no Vulkan driver (?novulkan)." };
  }
  return {
    device: { name: "Browser preview GPU", kind: "discrete", driver: "-", driverInfo: "-", apiVersion: "1.3.0" },
    ready: true,
    problem: null,
  };
}

export async function getStatus(): Promise<Status> {
  if (isTauri()) return invoke<Status>("status");
  return { network: navigator.onLine, controllers: 0 };
}

export async function runPowerAction(action: PowerAction): Promise<void> {
  if (isTauri()) return invoke("power", { action });
  throw new Error(`Browser preview: "${action}" only works on the console.`);
}
