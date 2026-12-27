import { useEffect, useRef, useState } from "react";
import { api, errText } from "./api";
import { friendlyGoogleSignInError } from "./syncerror";

/** What a sign-in ends with after Cancel (oauth.rs). Not worth a message. */
export const SIGN_IN_CANCELLED = "Sign-in cancelled.";

/** Sign in again to an account Aru knows. Aru can't see Google's page being
 * closed, so this never locks: starting again while it waits opens a new page,
 * and whichever page gets finished counts. */
export function useSignInAgain(onDone: (email: string) => void, onError: (why: string | null) => void) {
  const [waiting, setWaiting] = useState<string | null>(null);
  const live = useRef(true);
  const attempt = useRef(0);
  const latest = useRef("");
  const last = useRef(0);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const start = (email: string) => {
    // A double click is one press.
    if (Date.now() - last.current < 1000) return;
    last.current = Date.now();
    const mine = ++attempt.current;
    latest.current = email;
    setWaiting(email);
    onError(null);
    api
      .accountAdd(email)
      .then(() => {
        if (!live.current) return;
        setWaiting((now) => (now === email ? null : now));
        // Signed in: another page left open for it has nothing more to say.
        if (latest.current === email) attempt.current++;
        onDone(email);
      })
      .catch((e) => {
        // An older page giving up says nothing about the newest one.
        if (!live.current || attempt.current !== mine) return;
        setWaiting(null);
        if (errText(e) !== SIGN_IN_CANCELLED) onError(friendlyGoogleSignInError(errText(e)));
      });
  };
  return { waiting, start };
}

/** True once you're back in this window while `waiting`, and still not done a
 * few seconds later: Google's page was probably closed. */
export function useCameBack(waiting: boolean) {
  const [back, setBack] = useState(false);
  useEffect(() => {
    setBack(false);
    if (!waiting) return;
    let t: ReturnType<typeof setTimeout> | undefined;
    const focus = () => {
      clearTimeout(t);
      t = setTimeout(() => setBack(true), 2000);
    };
    const blur = () => clearTimeout(t);
    window.addEventListener("focus", focus);
    window.addEventListener("blur", blur);
    return () => {
      clearTimeout(t);
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", blur);
    };
  }, [waiting]);
  return back;
}
