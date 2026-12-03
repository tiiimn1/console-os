import type { Game } from "../backend/api";
import "./GameTile.css";

/** Two hues picked from the title, so a game keeps its colours. */
function hues(text: string): [number, number] {
  let hash = 2166136261;
  for (const char of text) hash = Math.imul(hash ^ char.codePointAt(0)!, 16777619);
  const first = (hash >>> 0) % 360;
  return [first, (first + 40 + ((hash >>> 12) % 60)) % 360];
}

/** The game's icon0.png, or an original generated tile with its title. */
export function GameTile({ game }: { game: Game }) {
  if (game.icon) return <img className="game-tile" src={game.icon} alt="" draggable={false} />;
  const [from, to] = hues(game.title);
  return (
    <div
      className="game-tile game-tile--generated"
      style={{ background: `linear-gradient(135deg, hsl(${from} 38% 24%), hsl(${to} 46% 40%))` }}
    >
      <span>{game.title}</span>
    </div>
  );
}
