/** Original 24x24 line icons, stroked with the current text colour. */
const paths = {
  library: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  settings: "M4 7h9M19 7h1M4 17h1M11 17h9M16 4.5v5M8 14.5v5",
  power: "M12 3v8M7.5 6.2a8 8 0 1 0 9 0",
  restart: "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M17.8 2.8v4.4h-4.4",
  back: "M10 6l-6 6 6 6M4 12h16",
  display: "M3 5h18v11H3zM8 20h8M12 16v4",
  sound: "M4 9h4l5-4v14l-5-4H4zM16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11",
  network: "M12 4v5M5 20v-5h14v5M12 9v6M9 4h6",
  networkOff: "M12 4v5M5 20v-5h14v5M12 9v6M9 4h6M3 3l18 18",
  controller: "M7 8h10a4.5 4.5 0 0 1 4.4 5.400l-.5 2.5a2.4 2.4 0 0 1-4.2 1.1L15 15H9l-1.7 2a2.4 2.4 0 0 1-4.2-1.100l-.5-2.5A4.500 4.500 0 0 1 7 8zM8 10v3M6.500 11.5h3M16 11.500h.01",
  info: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v6M12 7.500h.01",
  folder: "M3 6h6l2 2.500h10V19H3z",
  menu: "M5 7h14M5 12h14M5 17h14",
  export: "M12 15V3.500M7.500 8l4.500-4.500L16.500 8M4.500 14v6h15v-6",
  warning: "M12 3.500L2.500 20h19zM12 9.500v5M12 17.500h.01",
  home: "M4 11l8-7 8 7M6.500 9.500V20h11V9.500",
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name, className }: { name: IconName; className?: string }) {
  return (
    <svg className={className ? `icon ${className}` : "icon"} viewBox="0 0 24 24" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  );
}
