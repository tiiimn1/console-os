import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { Game } from "../backend/api";
import { playSound } from "../audio/sfx";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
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
}

export function HomeScreen({ games, active, onOpen, warning }: Props) {
  const tiles = games.length ? games : [emptyTile];
  const [focus, setFocus] = useState(initialFocus);
  const [notice, setNotice] = useState("");
  // The ref is current immediately, even for two inputs within one frame.
  const focusRef = useRef(focus);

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
      else setNotice("Copy extracted game folders to /home/player/games.");
      return;
    }
    const next = moveFocus(current, action, tiles.length);
    if (next === current) return;
    focusRef.current = next;
    setFocus(next);
    setNotice("");
    playSound(action === "back" ? "back" : "move");
  }, active);

  const inGames = focus.zone === "games";
  const selected = tiles[focus.game];

  return (
    <main className={active ? "screen home" : "screen home screen--hidden"}>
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
              {game.icon ? <img src={game.icon} alt="" /> : <Icon name="folder" className="tile__placeholder" />}
            </li>
          ))}
        </ul>
        <div className="games__caption" key={selected.id}>
          <h1>{selected.title}</h1>
          {!games.length && <p>Copy extracted game folders to /home/player/games</p>}
        </div>
      </section>

      <p className="notice" role="status">
        {notice}
      </p>
      <HintBar hints={[{ key: "Enter", button: "south", label: "Select" }]} />
    </main>
  );
}
