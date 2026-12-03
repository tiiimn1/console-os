/** Focus movement in the library, free of any UI code. */
import type { Action } from "../input/actions";

/** Tiles per row of the installed games grid. */
export const COLUMNS = 6;

export interface LibraryFocus {
  /** The USB drive row on top (when a drive has games), or the installed grid. */
  zone: "usb" | "installed";
  index: number;
}

export interface LibraryCounts {
  usb: number;
  installed: number;
}

/** Where focus starts, and where it goes when its zone empties. */
export function settleFocus(focus: LibraryFocus, counts: LibraryCounts): LibraryFocus {
  let zone = focus.zone;
  if (zone === "usb" && counts.usb === 0) zone = "installed";
  if (zone === "installed" && counts.installed === 0 && counts.usb > 0) zone = "usb";
  const length = zone === "usb" ? counts.usb : counts.installed;
  const index = Math.max(0, Math.min(zone === focus.zone ? focus.index : 0, length - 1));
  return zone === focus.zone && index === focus.index ? focus : { zone, index };
}

/** Returns the same object when the action does not move anything. */
export function moveLibraryFocus(focus: LibraryFocus, action: Action, counts: LibraryCounts): LibraryFocus {
  const { zone, index } = focus;
  const length = zone === "usb" ? counts.usb : counts.installed;
  let next = focus;
  switch (action) {
    case "left":
      if (zone === "usb" || index % COLUMNS > 0) next = { zone, index: Math.max(index - 1, 0) };
      break;
    case "right":
      if (index + 1 < length && (zone === "usb" || (index + 1) % COLUMNS > 0)) next = { zone, index: index + 1 };
      break;
    case "up":
      if (zone === "installed" && index >= COLUMNS) next = { zone, index: index - COLUMNS };
      else if (zone === "installed" && counts.usb > 0) next = { zone: "usb", index: Math.min(index, counts.usb - 1) };
      break;
    case "down":
      if (zone === "usb" && counts.installed > 0) next = { zone: "installed", index: Math.min(index, COLUMNS - 1, counts.installed - 1) };
      else if (zone === "installed" && index + COLUMNS < length) next = { zone, index: index + COLUMNS };
      else if (zone === "installed" && Math.floor(index / COLUMNS) < Math.floor((length - 1) / COLUMNS)) next = { zone, index: length - 1 };
      break;
  }
  return next.zone === focus.zone && next.index === focus.index ? focus : next;
}
