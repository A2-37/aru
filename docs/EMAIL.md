# Connect your email (about a minute)

Aru needs no account of its own, no API keys and no server. Gmail connects with **Sign in with Google**, using a free key Google makes for you on one page, and other mail over IMAP with an **app password**. Calendars come from their private iCal link. Events you add in Aru stay on your computer unless you pick a Google account under **Save to**, which saves that event to that Google Calendar. Everything else stays on your computer: passwords and links sit in Windows Credential Manager, the macOS Keychain or your Linux keyring, and data in a local SQLite file.

The last stop of the first-run tour does this for you, or find it later in Settings → Email accounts.

1. **Gmail:** press **Sign in with Google**, on the notch or in Settings.
   - The first time, Google opens a page that's already filled in. Tick **I agree**, press **Continue**, then **Download JSON**. Aru finds the file in your Downloads folder and opens Google's sign-in by itself. Pick the same Google account and allow it. This takes about a minute, once for each Google account; after that it's one click.
   - Why the extra page? Aru has no server and no shared key, so the key belongs to you and works only for your account.
   - If Google's page doesn't work for you (some work and school accounts can't make keys), press **Page not working?** for the longer way, or type your address and choose **Other way** to use an app password (it needs 2-Step Verification on).
2. **Other mail:** type your email, click **Get an app password**, create one named Aru and copy it. Aru picks it up from your clipboard and connects by itself.
3. Calendar: Google sign-in brings it along. With an app password, click **Open my calendar settings**, which opens the right page in Google Calendar, and copy **Secret address in iCal format**. Aru picks that up from your clipboard too. On iCloud, share your calendar as a public calendar and copy its link. You can skip this step.

This works with Gmail, Zoho, iCloud, Yahoo, Fastmail, AOL and most other IMAP mail. Outlook.com doesn't work yet, because Microsoft no longer accepts app passwords from other apps.
