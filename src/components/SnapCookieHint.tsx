import { useEffect, useState } from "react";
import { api } from "../lib/api";

let snapProbe: Promise<boolean> | null = null;

function probeSnap(): Promise<boolean> {
  if (!snapProbe) snapProbe = api.info().then((info) => info.isSnap === true).catch(() => false);
  return snapProbe;
}

/** A confined Snap can read a browser's profile only after that browser's plug is connected. */
export default function SnapCookieHint({ browser }: { browser: string }) {
  const [isSnap, setIsSnap] = useState(false);
  useEffect(() => { probeSnap().then(setIsSnap); }, []);
  if (!isSnap || !browser || browser === "none") return null;
  // Chromium-family cookies are encrypted with a key held in the desktop keyring.
  const command = browser === "firefox"
    ? "sudo snap connect downman:read-firefox-secrets"
    : `sudo snap connect downman:read-${browser}-secrets && sudo snap connect downman:password-manager-service`;
  return (
    <p className="text-xs text-slate-500">
      Snap: to let DownMan use {browser}'s signed-in session, run this once in a terminal:{" "}
      <code className="font-mono select-all break-all">{command}</code>
    </p>
  );
}
