import "./Background.css";

/**
 * "Drifting embers": a few large soft light pools that slowly move and breathe
 * under a faint film grain. Only transform and opacity are animated, so it
 * stays cheap; `still` freezes it for machines without GPU rendering.
 */
export function Background({ still }: { still: boolean }) {
  return (
    <div className={still ? "background background--still" : "background"} aria-hidden="true">
      <div className="pool pool--amber" />
      <div className="pool pool--rose" />
      <div className="pool pool--teal" />
      <div className="pool pool--steel" />
      <div className="grain" />
    </div>
  );
}
