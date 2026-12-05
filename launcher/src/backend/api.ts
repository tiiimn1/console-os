/**
 * Everything the UI asks of the system. In a plain browser (`npm run dev`)
 * there is no backend, so each call has a harmless stand-in.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { cancelSimulatedImport, demoDrives, demoGames, simulateGame, simulateImport } from "./demo";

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
  /** NVIDIA driver choice made at boot, e.g. "NVIDIA 595.112.13 (proprietary)". */
  graphicsDriver: string;
  /** Kernel drivers of all GPUs, e.g. "amdgpu, nvidia". */
  kernelGpuDrivers: string;
  /** The GPU the display runs on, e.g. "card1 (nvidia)". */
  displayGpu: string;
}

export interface Status {
  network: boolean;
  controllers: number;
}

export interface VulkanDevice {
  /** `vendor:device` PCI IDs in hex, e.g. "10de:2c05". */
  id: string;
  name: string;
  /** "discrete", "integrated", "virtual", "cpu" or "other". */
  kind: string;
  driver: string;
  driverInfo: string;
  apiVersion: string;
}

export interface VulkanInfo {
  /** Every Vulkan device. */
  devices: VulkanDevice[];
  /** The GPU chosen for games in Settings; null for automatic. */
  selected: string | null;
  /** The device games run on. */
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
    graphicsDriver: "Open drivers (Mesa)",
    kernelGpuDrivers: "-",
    displayGpu: "-",
  };
}

export async function getVulkanInfo(): Promise<VulkanInfo> {
  if (isTauri()) return invoke<VulkanInfo>("vulkan_info");
  if (new URLSearchParams(window.location.search).has("novulkan")) {
    return { devices: [], selected: null, device: null, ready: false, problem: "Browser preview: no Vulkan driver (?novulkan)." };
  }
  const devices = previewDevices;
  const device = devices.find((d) => d.id === previewGpu) ?? devices[0];
  return { devices, selected: previewGpu, device, ready: true, problem: null };
}

const previewDevices: VulkanDevice[] = [
  { id: "10de:2c05", name: "Preview dedicated GPU", kind: "discrete", driver: "nvk", driverInfo: "Mesa", apiVersion: "1.4.0" },
  { id: "1002:164e", name: "Preview integrated GPU", kind: "integrated", driver: "radv", driverInfo: "Mesa", apiVersion: "1.4.0" },
];
let previewGpu: string | null = null;

/** The GPU games run on: a device id, or null to let shadPS4 choose. */
export async function setGameGpu(id: string | null): Promise<void> {
  if (isTauri()) return invoke("set_game_gpu", { id });
  previewGpu = id;
}

export async function getStatus(): Promise<Status> {
  if (isTauri()) return invoke<Status>("status");
  return { network: navigator.onLine, controllers: 0 };
}

export async function runPowerAction(action: PowerAction): Promise<void> {
  if (isTauri()) return invoke("power", { action });
  throw new Error(`Browser preview: "${action}" only works on the console.`);
}

/** Call `handler` for each backend event of this name; returns the unsubscribe. */
function subscribe<T>(event: string, handler: (payload: T) => void): () => void {
  if (!isTauri()) return () => {};
  const unlisten = listen<T>(event, ({ payload }) => handler(payload));
  return () => void unlisten.then((stop) => stop());
}

export interface UsbGame {
  /** Path of the folder on the drive. */
  path: string;
  /** Folder name in the library after the import. */
  folder: string;
  title: string;
  titleId?: string | null;
  installed: boolean;
}

export interface Drive {
  name: string;
  label: string;
  mountPoint: string;
  games: UsbGame[];
}

export async function getUsbDrives(): Promise<Drive[]> {
  if (isTauri()) return invoke<Drive[]>("usb_drives");
  return new URLSearchParams(window.location.search).has("usb") ? demoDrives : [];
}

export function onUsbDrives(handler: (drives: Drive[]) => void): () => void {
  return subscribe("usb-drives", handler);
}

export interface ImportProgress {
  title: string;
  copied: number;
  total: number;
}

export interface ImportFinished {
  title: string;
  gameId: string | null;
  cancelled: boolean;
  error: string | null;
}

export interface ImportCallbacks {
  onProgress: (progress: ImportProgress) => void;
  onFinished: (result: ImportFinished) => void;
}

/** Start copying a game from a USB drive; progress arrives through the callbacks. */
export async function importGame(game: UsbGame, callbacks: ImportCallbacks): Promise<() => void> {
  if (!isTauri()) return simulateImport(game, callbacks);
  const stopProgress = subscribe("import-progress", callbacks.onProgress);
  const stopFinished = subscribe<ImportFinished>("import-finished", (result) => {
    stop();
    callbacks.onFinished(result);
  });
  const stop = () => {
    stopProgress();
    stopFinished();
  };
  try {
    await invoke("import_game", { path: game.path, folder: game.folder, title: game.title });
  } catch (error) {
    stop();
    throw error;
  }
  return stop;
}

export async function cancelImport(): Promise<void> {
  if (isTauri()) return invoke("cancel_import");
  cancelSimulatedImport();
}

export function formatSize(bytes: number): string {
  const gib = 1024 ** 3;
  if (bytes >= gib) return `${(bytes / gib).toFixed(1)} GB`;
  return `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
}

export interface GameExit {
  gameId: string;
  title: string;
  /** Ended by holding the home button. */
  forced: boolean;
  /** Ended on its own with an error. */
  crashed: boolean;
  /** "exit code 1", "signal 11 (SIGSEGV)". */
  reason: string;
  seconds: number;
  logPath: string;
  /** The last log lines, when it crashed. */
  logTail: string[];
}

/**
 * Start a game. Its window covers the launcher while it runs; `onExit`
 * gets called once it ended.
 */
export async function launchGame(game: Game, onExit: (exit: GameExit) => void): Promise<void> {
  if (!isTauri()) return simulateGame(game, onExit);
  const stop = subscribe<GameExit>("game-exited", (exit) => {
    stop();
    onExit(exit);
  });
  try {
    await invoke("launch_game", { id: game.id });
  } catch (error) {
    stop();
    throw error;
  }
}

/** Copy logs for bug reports to a USB drive; returns the folder written there. */
export async function exportLogs(drive: Drive): Promise<string> {
  if (isTauri()) return invoke<string>("export_logs", { drive: drive.name });
  await new Promise((resolve) => setTimeout(resolve, 800));
  return "console-os-logs-20261204-120000";
}
