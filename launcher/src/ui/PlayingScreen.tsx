import "./PlayingScreen.css";

/**
 * Under the running game: cage shows the game's window on top of the
 * launcher. Seen while the game starts, and if it never opens a window.
 * Input does not reach the launcher meanwhile (the backend holds it back).
 */
export function PlayingScreen({ title }: { title: string }) {
  return (
    <div className="playing" role="status">
      <p className="playing__label">Now playing</p>
      <h1>{title}</h1>
      <p className="playing__hint">Hold Home on the keyboard or the controller's home button for 2 seconds to quit.</p>
    </div>
  );
}
