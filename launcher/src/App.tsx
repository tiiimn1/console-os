import { isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import {
  getGames,
  getSystemInfo,
  getUsbDrives,
  getVulkanInfo,
  launchGame,
  onUsbDrives,
  type GameExit,
  type Drive,
  type Game,
} from "./backend/api";
import { useActions } from "./input/InputProvider";
import { suppressUntilReleased } from "./input/keyboard";
import { FUNCTIONS, type HomeFunction } from "./screens/homeModel";
import { HomeScreen } from "./screens/HomeScreen";
import { LibraryScreen } from "./screens/LibraryScreen";
import { PowerMenu } from "./screens/PowerMenu";
import { SettingsScreen } from "./screens/SettingsScreen";
import { Background } from "./ui/Background";
import { Dialog } from "./ui/Dialog";
import { GameExitDialog } from "./ui/GameExitDialog";
import { PlayingScreen } from "./ui/PlayingScreen";
import { StatusBar } from "./ui/StatusBar";

/** Browser preview only: `?screen=library` starts on that screen. */
function previewScreen(): HomeFunction | null {
  if (isTauri()) return null;
  const screen = new URLSearchParams(window.location.search).get("screen");
  return FUNCTIONS.find((name) => name === screen) ?? null;
}

export function App() {
  const [open, setOpen] = useState<HomeFunction | null>(previewScreen);
  const [still, setStill] = useState(false);
  const [games, setGames] = useState<Game[]>([]);
  const [gpuWarning, setGpuWarning] = useState<string | null>(null);
  const [drives, setDrives] = useState<Drive[]>([]);
  const [focusRequest, setFocusRequest] = useState<{ id: string } | null>(null);
  /** Title of the running game. */
  const [playing, setPlaying] = useState<string | null>(null);
  const [gameExit, setGameExit] = useState<GameExit | null>(null);
  // Browser preview only: `?gameexit` starts with a simulated crash report.
  useEffect(() => {
    if (!isTauri() && new URLSearchParams(window.location.search).has("gameexit")) {
      void launchGame({ id: "preview", title: "Preview Game" }, setGameExit);
    }
  }, []);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const close = () => setOpen(null);
  const homeVisible = open === null || open === "power";

  const refreshGames = useCallback(() => {
    getGames().then(setGames, (error) => console.warn("library scan failed", error));
  }, []);

  // Rescan whenever the home screen comes back, e.g. after copying games.
  useEffect(() => {
    if (homeVisible) refreshGames();
  }, [homeVisible, refreshGames]);

  useEffect(() => {
    getUsbDrives().then(setDrives, (error) => console.warn("USB drives unavailable", error));
    return onUsbDrives(setDrives);
  }, []);

  const importable = drives.reduce((sum, drive) => sum + drive.games.filter((game) => !game.installed).length, 0);
  const usbHint = importable
    ? `USB drive: ${importable === 1 ? "1 game" : `${importable} games`} to import. Open the Library.`
    : null;

  const refreshGpuWarning = useCallback(() => {
    getVulkanInfo().then(
      (info) => setGpuWarning(info.problem),
      (error) => console.warn("vulkan info unavailable", error),
    );
  }, []);

  const imported = useCallback(
    (gameId: string) => {
      setFocusRequest({ id: gameId });
      refreshGames();
    },
    [refreshGames],
  );

  const launch = (game: Game) => {
    if (playing) return;
    setPlaying(game.title);
    launchGame(game, (exit) => {
      setPlaying(null);
      refreshGames();
      // Ended by holding Home: the key may still be down.
      if (exit.forced) suppressUntilReleased("home");
      if (exit.crashed) setGameExit(exit);
    }).catch((error) => {
      setPlaying(null);
      setLaunchError(error instanceof Error ? error.message : String(error));
    });
  };

  // Nothing needs to move behind a running game.
  useEffect(() => {
    document.body.classList.toggle("paused", playing !== null);
  }, [playing]);

  useEffect(() => {
    // Without GPU rendering a moving background costs too much CPU.
    getSystemInfo().then(
      (info) => setStill(!info.gpuRendering),
      (error) => console.warn("system info unavailable", error),
    );
    refreshGpuWarning();
  }, [refreshGpuWarning]);

  return (
    <>
      <Background still={still} />
      {/* Stays mounted so that the focus position survives other screens. */}
      <HomeScreen
        games={games}
        active={homeVisible}
        onOpen={setOpen}
        onLaunch={launch}
        warning={gpuWarning}
        hint={usbHint}
        focusRequest={focusRequest}
      />
      {open === "settings" && <SettingsScreen drives={drives} onClose={close} onGpuChanged={refreshGpuWarning} />}
      {open === "library" && (
        <LibraryScreen games={games} drives={drives} onClose={close} onLaunch={launch} onImported={imported} />
      )}
      <StatusBar />
      {open === "power" && <PowerMenu onClose={close} />}
      {playing !== null && <PlayingScreen title={playing} />}
      {gameExit && <GameExitDialog exit={gameExit} onClose={() => setGameExit(null)} />}
      {launchError && <LaunchErrorDialog message={launchError} onClose={() => setLaunchError(null)} />}
    </>
  );
}

function LaunchErrorDialog({ message, onClose }: { message: string; onClose: () => void }) {
  useActions(({ action }) => {
    if (action === "confirm" || action === "back" || action === "home") onClose();
  });
  return (
    <Dialog title="The game could not start" tone="danger" hints={[{ key: "Enter", button: "south", label: "OK" }]}>
      <p>{message}</p>
    </Dialog>
  );
}
