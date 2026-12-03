import { playSound } from "../audio/sfx";
import type { Game } from "../backend/api";
import { useActions } from "../input/InputProvider";
import { HintBar } from "../ui/HintBar";
import "./LibraryScreen.css";

/** Placeholder until the library scan exists. */
export function LibraryScreen({ games, onClose }: { games: Game[]; onClose: () => void }) {
  useActions(({ action }) => {
    if (action !== "back" && action !== "home") return;
    playSound("back");
    onClose();
  });

  return (
    <main className="screen library">
      <h1 className="screen__title">Library</h1>
      <p className="library__text">
        {games.length ? `${games.length} games` : "No games yet. Copy extracted game folders to /home/player/games."}
      </p>
      <ul className="library__grid">
        {games.map((game) => (
          <li key={game.id}>
            {game.icon && <img src={game.icon} alt="" />}
            <span>{game.title}</span>
          </li>
        ))}
      </ul>
      <HintBar hints={[{ key: "Esc", button: "east", label: "Back" }]} />
    </main>
  );
}
