import { useEffect, useState } from "react";
import { getStatus, type Status } from "../backend/api";
import { Icon } from "./Icon";
import "./StatusBar.css";

const time = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });
const REFRESH_MS = 2000;

export function StatusBar() {
  const [now, setNow] = useState(() => new Date());
  const [status, setStatus] = useState<Status>({ network: false, controllers: 0 });

  useEffect(() => {
    const refresh = () => {
      setNow(new Date());
      getStatus().then(setStatus, (error) => console.warn("status unavailable", error));
    };
    refresh();
    const timer = setInterval(refresh, REFRESH_MS);
    return () => clearInterval(timer);
  }, []);

  return (
    <header className="status">
      <span className={status.controllers ? "status__item" : "status__item status__item--off"}>
        <Icon name="controller" />
        {status.controllers > 1 && <span>{status.controllers}</span>}
      </span>
      <span className={status.network ? "status__item" : "status__item status__item--off"}>
        <Icon name={status.network ? "network" : "networkOff"} />
      </span>
      <time className="status__clock">{time.format(now)}</time>
    </header>
  );
}
