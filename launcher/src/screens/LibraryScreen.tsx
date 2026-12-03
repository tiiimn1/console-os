import { useEffect, useRef, useState } from "react";
import { playSound } from "../audio/sfx";
import {
  cancelImport,
  formatSize,
  importGame,
  type Drive,
  type Game,
  type ImportProgress,
  type UsbGame,
} from "../backend/api";
import { useActions } from "../input/InputProvider";
import { Dialog, ProgressBar } from "../ui/Dialog";
import { GameTile } from "../ui/GameTile";
import { HintBar } from "../ui/HintBar";
import { moveLibraryFocus, settleFocus, type LibraryFocus } from "./libraryModel";
import "./LibraryScreen.css";

type ImportDialog =
  | { kind: "confirm"; game: UsbGame }
  | { kind: "progress"; progress: ImportProgress; cancelling: boolean }
  | { kind: "result"; title: string; message: string; failed: boolean };

interface Props {
  games: Game[];
  drives: Drive[];
  onClose: () => void;
  onLaunch: (game: Game) => void;
  /** A game was imported; `gameId` is its library folder. */
  onImported: (gameId: string) => void;
}

const select = { key: "Enter", button: "south", label: "Select" } as const;
const back = { key: "Esc", button: "east", label: "Back" } as const;

export function LibraryScreen({ games, drives, onClose, onLaunch, onImported }: Props) {
  const usbGames = drives.flatMap((drive) => drive.games);
  const counts = { usb: usbGames.length, installed: games.length };
  const [focus, setFocus] = useState<LibraryFocus>(() =>
    settleFocus({ zone: "installed", index: 0 }, counts),
  );
  const [dialog, setDialog] = useState<ImportDialog | null>(null);
  const focusRef = useRef(focus);
  const dialogRef = useRef(dialog);
  dialogRef.current = dialog;
  const focusedElement = useRef<HTMLLIElement | null>(null);

  // Drives come and go, and imports add games: keep the focus valid.
  const settled = settleFocus(focusRef.current, counts);
  if (settled !== focusRef.current) {
    focusRef.current = settled;
    setFocus(settled);
  }

  useEffect(() => {
    focusedElement.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [focus]);

  const startImport = (game: UsbGame) => {
    setDialog({ kind: "progress", progress: { title: game.title, copied: 0, total: 0 }, cancelling: false });
    importGame(game, {
      onProgress: (progress) =>
        setDialog((current) => (current?.kind === "progress" ? { ...current, progress } : current)),
      onFinished: (result) => {
        if (result.gameId) {
          setDialog({ kind: "result", title: "Import complete", message: `${result.title} is in your library now.`, failed: false });
          onImported(result.gameId);
        } else if (result.cancelled) {
          setDialog(null);
        } else {
          setDialog({ kind: "result", title: "Import failed", message: result.error ?? "Unknown error.", failed: true });
        }
      },
    }).catch((error) =>
      setDialog({ kind: "result", title: "Import failed", message: String(error), failed: true }),
    );
  };

  useActions(({ action }) => {
    const current = dialogRef.current;
    if (current?.kind === "confirm") {
      if (action === "confirm") {
        playSound("confirm");
        startImport(current.game);
      } else if (action === "back" || action === "home") {
        playSound("back");
        setDialog(null);
      }
      return;
    }
    if (current?.kind === "progress") {
      if ((action === "back" || action === "home") && !current.cancelling) {
        playSound("back");
        setDialog({ ...current, cancelling: true });
        void cancelImport();
      }
      return;
    }
    if (current?.kind === "result") {
      if (action === "confirm" || action === "back" || action === "home") {
        playSound("back");
        setDialog(null);
      }
      return;
    }

    const at = focusRef.current;
    if (action === "back" || action === "home") {
      playSound("back");
      onClose();
      return;
    }
    if (action === "confirm") {
      if (at.zone === "installed" && games[at.index]) {
        playSound("confirm");
        onLaunch(games[at.index]);
      } else if (at.zone === "usb" && usbGames[at.index]) {
        const game = usbGames[at.index];
        playSound("confirm");
        setDialog(
          game.installed
            ? { kind: "result", title: game.title, message: "This game is in your library already.", failed: false }
            : { kind: "confirm", game },
        );
      }
      return;
    }
    const next = moveLibraryFocus(at, action, counts);
    if (next === at) return;
    focusRef.current = next;
    setFocus(next);
    playSound("move");
  });

  const focusedRef = (zone: LibraryFocus["zone"], index: number) =>
    focus.zone === zone && focus.index === index ? focusedElement : undefined;
  const tileClass = (zone: LibraryFocus["zone"], index: number) =>
    focus.zone === zone && focus.index === index ? "library__item library__item--focused" : "library__item";

  return (
    <main className="screen library">
      <h1 className="screen__title">Library</h1>
      <div className="library__body">
        {usbGames.length > 0 && (
          <section className="library__section">
            <h2>
              On USB drive <span>{drives.map((drive) => drive.label).join(", ")}</span>
            </h2>
            <ul className="library__row">
              {usbGames.map((game, index) => (
                <li className={tileClass("usb", index)} key={game.path} ref={focusedRef("usb", index)}>
                  <div className="library__tile">
                    <GameTile game={{ id: game.path, title: game.title }} />
                    <span className={game.installed ? "library__badge library__badge--done" : "library__badge"}>
                      {game.installed ? "In library" : "Import"}
                    </span>
                  </div>
                  <span className="library__name">{game.title}</span>
                </li>
              ))}
            </ul>
          </section>
        )}
        <section className="library__section">
          <h2>
            Installed <span>{games.length === 1 ? "1 game" : `${games.length} games`}</span>
          </h2>
          {games.length === 0 ? (
            <p className="library__empty">
              No games yet. Plug in a USB drive with extracted game folders to import them, or copy them to
              /home/player/games.
            </p>
          ) : (
            <ul className="library__grid">
              {games.map((game, index) => (
                <li className={tileClass("installed", index)} key={game.id} ref={focusedRef("installed", index)}>
                  <div className="library__tile">
                    <GameTile game={game} />
                  </div>
                  <span className="library__name">{game.title}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {!dialog && (
        <HintBar
          hints={
            focus.zone === "usb" ? [{ ...select, label: "Import" }, back] : games.length ? [{ ...select, label: "Play" }, back] : [back]
          }
        />
      )}
      {dialog?.kind === "confirm" && (
        <Dialog title="Import game" hints={[{ ...select, label: "Import" }, { ...back, label: "Cancel" }]}>
          <p>
            Copy <strong>{dialog.game.title}</strong> from the USB drive into the library? The drive itself is not
            changed.
          </p>
        </Dialog>
      )}
      {dialog?.kind === "progress" && (
        <Dialog title={dialog.cancelling ? "Cancelling ..." : "Importing ..."} hints={dialog.cancelling ? [] : [{ ...back, label: "Cancel" }]}>
          <p>
            <strong>{dialog.progress.title}</strong>
          </p>
          <ProgressBar value={dialog.progress.total ? dialog.progress.copied / dialog.progress.total : 0} />
          <p>
            {dialog.progress.total
              ? `${formatSize(dialog.progress.copied)} of ${formatSize(dialog.progress.total)}`
              : "Checking the game folder ..."}
          </p>
        </Dialog>
      )}
      {dialog?.kind === "result" && (
        <Dialog title={dialog.title} tone={dialog.failed ? "danger" : "normal"} hints={[{ ...select, label: "OK" }]}>
          <p>{dialog.message}</p>
        </Dialog>
      )}
    </main>
  );
}
