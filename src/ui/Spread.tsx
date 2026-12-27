import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { REPO_URL, SHARE_POST, SHARE_TO } from "../lib/star";
import { Copy, Share2, Star } from "./icons";

/** Star and Share, at the top of the notch board and the main window. They only
 *  open a page in the browser; Aru sends nothing itself. */
export function Spread({ words, onStar }: { words?: boolean; onStar: () => void }) {
  const [open, setOpen] = useState(false);
  const [note, setNote] = useState("");
  const box = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(""), 6000);
    return () => window.clearTimeout(id);
  }, [note]);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      box.current?.querySelector<HTMLElement>("[aria-expanded]")?.focus();
    };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", esc, true);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", esc, true);
    };
  }, [open]);

  const go = (url: string) => openUrl(url).catch(() => setNote("Couldn’t open your browser"));
  const copy = () => api.clipCopy(SHARE_POST).catch(() => navigator.clipboard.writeText(SHARE_POST));
  const share = async (to: keyof typeof SHARE_TO | "copy") => {
    setOpen(false);
    if (to === "x") return void go(SHARE_TO.x);
    // LinkedIn doesn't promise to fill the post in, so the words are copied too.
    const copied = await copy().then(() => true, () => false);
    if (to === "linkedin") {
      if (copied) setNote("Copied too. Paste if LinkedIn opens empty");
      return void go(SHARE_TO.linkedin);
    }
    setNote(copied ? "Copied" : "Couldn’t copy");
  };
  const star = () => {
    onStar();
    void go(REPO_URL);
  };

  const look = words ? "btn ghost sm" : "icon-btn";
  return (
    <span className="spread" ref={box}>
      <button className={look} onClick={star} aria-label="Star Aru on GitHub" {...(words ? { title: "Star Aru on GitHub" } : { "data-tip": "Star on GitHub" })}>
        <Star aria-hidden />
        {words && "Star"}
      </button>
      <button
        className={`${look} ${open ? "on" : ""}`}
        onClick={() => (setNote(""), setOpen((o) => !o))}
        aria-label="Share Aru"
        aria-expanded={open}
        {...(words ? { title: "Share Aru" } : open || note ? {} : { "data-tip": "Share Aru" })}
      >
        <Share2 aria-hidden />
        {words && "Share"}
      </button>
      {open && (
        <span className="spread-pop" role="group" aria-label="Share Aru on">
          <button onClick={() => void share("x")}>
            <Mark d={X_MARK} /> X (Twitter)
          </button>
          <button onClick={() => void share("linkedin")}>
            <Mark d={IN_MARK} /> LinkedIn
          </button>
          <button onClick={() => void share("copy")}>
            <Copy aria-hidden /> Copy the words
          </button>
        </span>
      )}
      {note && (
        <span className="spread-pop spread-note" role="status">
          {note}
        </span>
      )}
    </span>
  );
}

function Mark({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden>
      <path d={d} />
    </svg>
  );
}
const X_MARK = "M18.24 2.25h3.31l-7.23 8.26 8.5 11.24h-6.66l-5.21-6.82-5.97 6.82H1.68l7.73-8.84L1.25 2.25h6.83l4.71 6.23zm-1.16 17.52h1.83L7.08 4.13H5.12z";
const IN_MARK = "M3 3h4v4H3zM3 9h4v12H3zM9.5 9h3.8v1.7c.6-1.1 2-2 3.9-2 3.6 0 4.3 2.3 4.3 5.4V21h-4v-6.1c0-1.5 0-3-1.9-3s-2.1 1.4-2.1 2.9V21h-4z";
