/** Invented titles with generated art, for judging the layout. */
import type { Drive, Game, GameExit, ImportCallbacks, UsbGame } from "./api";

function art(from: string, to: string, shape: string): string {
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240">` +
    `<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient>` +
    `<rect width="240" height="240" fill="url(#g)"/>${shape}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const soft = `fill="#fff" fill-opacity="0.22"`;

const games: Game[] = [
  { id: "orbit", title: "Hollow Orbit", icon: art("#3b2d5e", "#b0546b", `<circle cx="150" cy="95" r="62" ${soft}/>`) },
  { id: "tides", title: "Paper Tides", icon: art("#14464a", "#4fa391", `<path d="M0 170q60-50 120 0t120 0v70H0z" ${soft}/>`) },
  { id: "ember", title: "Ember Courier", icon: art("#5a2a14", "#e09a45", `<path d="M120 40l60 160H60z" ${soft}/>`) },
  { id: "garden", title: "Clockwork Garden", icon: art("#23361f", "#8ba35a", `<rect x="62" y="62" width="116" height="116" rx="30" ${soft}/>`) },
  { id: "signal", title: "Last Signal North", icon: art("#1d2b45", "#6c86ac", `<path d="M30 200L100 70l40 70 25-35 45 95z" ${soft}/>`) },
  { id: "kiln", title: "Kiln & Compass", icon: art("#4a1f2c", "#c06a52", `<circle cx="120" cy="120" r="70" fill="none" stroke="#fff" stroke-opacity="0.3" stroke-width="18"/>`) },
  { id: "moss", title: "Mosslight", icon: art("#0f2f33", "#6e9c6a", `<circle cx="80" cy="150" r="38" ${soft}/><circle cx="165" cy="85" r="24" ${soft}/>`) },
];

/** The first three get their art as background too; one has no art at all. */
export const demoGames: Game[] = [
  ...games.map((game, index) => (index < 3 ? { ...game, background: game.icon } : game)),
  { id: "plain", title: "A Game Without Art" },
];

/** `?usb`: a drive with two games, one of them in the library already. */
export const demoDrives: Drive[] = [
  {
    name: "sdb1",
    label: "GAMES",
    mountPoint: "/media/usb/sdb1",
    games: [
      { path: "/media/usb/sdb1/Lantern Run", folder: "Lantern Run", title: "Lantern Run", installed: false },
      { path: "/media/usb/sdb1/Hollow Orbit", folder: "orbit", title: "Hollow Orbit", installed: true },
    ],
  },
];

let cancelled = false;

export function cancelSimulatedImport(): void {
  cancelled = true;
}

/** A pretend import that takes a few seconds and can be cancelled. */
export function simulateImport(game: UsbGame, { onProgress, onFinished }: ImportCallbacks): () => void {
  const total = 4.2 * 1024 ** 3;
  let copied = 0;
  cancelled = false;
  const timer = setInterval(() => {
    if (cancelled) {
      clearInterval(timer);
      onFinished({ title: game.title, gameId: null, cancelled: true, error: null });
      return;
    }
    copied = Math.min(total, copied + total / 30);
    onProgress({ title: game.title, copied, total });
    if (copied >= total) {
      clearInterval(timer);
      onFinished({ title: game.title, gameId: game.folder, cancelled: false, error: null });
    }
  }, 150);
  return () => clearInterval(timer);
}

/** The browser cannot run games: pretend this one crashed at once. */
export async function simulateGame(game: Game, onExit: (exit: GameExit) => void): Promise<void> {
  setTimeout(
    () =>
      onExit({
        gameId: game.id,
        title: game.title,
        forced: false,
        crashed: true,
        reason: "signal 5 (SIGTRAP: an internal check of the emulator failed)",
        seconds: 0,
        logPath: `/home/player/.local/share/console-os/logs/${game.id}/20261203-120000.log`,
        logTail: [
          ...Array.from(
            { length: 9 },
            (_, i) => `[Render.Vulkan] <Info> (shadPS4:GpuComm) vk_pipeline_cache.cpp:630 CompileModule: Compiling shader 0x${(0xcdfcd9 + i).toString(16)} (browser preview line ${i + 1})`,
          ),
          "[Debug] <Critical> (shadPS4:GpuComm) assert.cpp:30 assert_fail_debug_msg: Assertion Failed!",
          "Simulated assertion message for the browser preview",
          "[Core] <Info> emulator.cpp:Shutdown: shutting down",
        ],
      }),
    300,
  );
}
