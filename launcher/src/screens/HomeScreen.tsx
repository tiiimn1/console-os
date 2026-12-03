import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { Game } from "../backend/api";
import { playSound } from "../audio/sfx";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
import { GameTile } from "../ui/GameTile";
import { Icon } from "../ui/Icon";
import { FUNCTIONS, initialFocus, moveFocus, type HomeFunction } from "./homeModel";
import "./HomeScreen.css";

const functionLabels: Record<HomeFunction, string> = {
  library: "Library",
  settings: "Settings",
  power: "Power",
};

const emptyTile: Game = { id: "empty", title: "No games yet" };
const NOTICE_MS = 3000;

interface Props {
  games: Game[];
  active: boolean;
  onOpen: (target: HomeFunction) => void;
  /** Shown at the top, e.g. when games cannot run on this GPU. */
  warning?: string | null;
  /** A line at the bottom while nothing else is said there. */
  hint?: string | null;
  /** Move the focus to this game once it is in `games` (a new object each time). */
  focusRequest?: { id: string } | null;
}

export function HomeScreen({ games, active, onOpen, warning, hint, focusRequest }: Props) {
  const tiles = games.length ? games : [emptyTile];
  const [focus, setFocus] = useState(initialFocus);
  const [notice, setNotice] = useState("");
  // The ref is current immediately, even for two inputs within one frame.
  const focusRef = useRef(focus);

  // Keep the focus on the same game when the list changes (rescans, imports).
  const focusedId = useRef<string | null>(null);
  useEffect(() => {
    if (focusRequest) focusedId.current = focusRequest.id;
  }, [focusRequest]);
  useEffect(() => {
    const current = focusRef.current;
    const wanted = focusedId.current;
    let index = wanted === null ? -1 : games.findIndex((game) => game.id === wanted);
    if (index < 0) index = Math.min(current.game, Math.max(games.length - 1, 0));
    focusedId.current = games.length ? games[index].id : null;
    if (index === current.game) return;
    const next = { ...current, game: index };
    focusRef.current = next;
    setFocus(next);
  }, [games, focusRequest]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), NOTICE_MS);
    return () => clearTimeout(timer);
  }, [notice]);

  useActions(({ action }) => {
    const current = focusRef.current;
    if (action === "confirm") {
      playSound("confirm");
      if (current.zone === "functions") onOpen(FUNCTIONS[current.func]);
      else if (games.length) setNotice("Starting games arrives with the emulator integration.");
      else onOpen("library");
      return;
    }
    const next = moveFocus(current, action, tiles.length);
    if (next === current) return;
    focusRef.current = next;
    setFocus(next);
    if (games.length) focusedId.current = games[next.game].id;
    setNotice("");
    playSound(action === "back" ? "back" : "move");
  }, active);

  const inGames = focus.zone === "games";
  const selected = tiles[Math.min(focus.game, tiles.length - 1)];

  return (
    <main className={active ? "screen home" : "screen home screen--hidden"}>
      {selected.background && (
        <div className="home__art" key={selected.id} aria-hidden="true">
          <img src={selected.background} alt="" draggable={false} />
        </div>
      )}
      {warning && (
        <p className="home__warning" role="alert">
          <Icon name="warning" />
          {warning}
        </p>
      )}
      <nav className="functions">
        {FUNCTIONS.map((name, index) => {
          const focused = !inGames && focus.func === index;
          return (
            <div className={focused ? "function function--focused" : "function"} key={name}>
              <span className="function__button">
                <Icon name={name} />
              </span>
              <span className="function__label">{functionLabels[name]}</span>
            </div>
          );
        })}
      </nav>

      <section className={inGames ? "games games--focused" : "games"}>
        <ul className="games__row" style={{ "--index": focus.game } as CSSProperties}>
          {tiles.map((game, index) => (
            <li className={index === focus.game ? "tile tile--selected" : "tile"} key={game.id}>
              {games.length ? <GameTile game={game} /> : <Icon name="folder" className="tile__placeholder" />}
            </li>
          ))}
        </ul>
        <div className="games__caption" key={selected.id}>
          <h1>{selected.title}</h1>
          {!games.length && <p>Import games from a USB drive in the Library, or copy game folders to /home/player/games</p>}
        </div>
      </section>

      <p className={notice ? "notice" : "notice notice--hint"} role="status">
        {notice || hint}
      </p>
      <HintBar hints={[{ key: "Enter", button: "south", label: "Select" }]} />
    </main>
  );
}
