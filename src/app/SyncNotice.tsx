import { RefreshCw } from "../ui/icons";
import { useState } from "react";
import { useSignInAgain } from "../lib/signin";
import { friendlySyncError, needsSignIn } from "../lib/syncerror";
import { Notice, Spinner } from "../ui/controls";

/** One account's sync error, in plain words, with Sign in again when that fixes it. */
export function SyncNotice({ account, error, onSignedIn }: { account: string; error: string; onSignedIn?: () => void }) {
  const [err, setErr] = useState<string | null>(null);
  const { waiting, start } = useSignInAgain(() => onSignedIn?.(), setErr);
  const signIn = needsSignIn(error) && account.includes("@");
  return (
    <Notice>
      {account ? `${account}: ` : ""}
      {err ?? friendlySyncError(error)}
      {signIn && (
        <>
          {" "}
          <button
            type="button"
            className="btn primary sm"
            onClick={() => start(account)}
          >
            {waiting ? <Spinner size={14} /> : <RefreshCw />} {waiting ? "Open Google again" : "Sign in again"}
          </button>
        </>
      )}
    </Notice>
  );
}
