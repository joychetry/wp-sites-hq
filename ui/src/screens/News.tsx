// SPDX-License-Identifier: GPL-3.0-or-later
// "What's new in version 1": shown once to a person whose data folder an earlier version made.
// Every line here is in CHANGELOG.md; add nothing it doesn't say.
import "../styles/screens/setup.css";
import { Button } from "../components/ui";
import { Page } from "../components/page";

const NEWS = [
  ["Backups, and a way back", "A site's files and database, copied to this computer and encrypted. Restore puts a site back, and you can undo that for 24 hours.", "Backups"],
  ["WordPress itself is checked for known problems", "Versions up to 0.7.0 compared plugins and themes, but missed WordPress. If you relied on that, look at Security now.", "Security"],
  ["Down means down", "A site counts as down only after three failed checks in a row. While this computer is offline, no site is marked down.", "Monitoring"],
  ["Safer updates", "The app checks the pages you choose before and after each update. If a plugin or theme breaks one, its old version goes back. WordPress can't be put back: the app says what broke.", "Updates"],
  ["Pictures before and after an update", "Your own Chrome, Edge, Chromium or Brave takes them, and the app says which sites look different. You compare them and decide.", "Updates"],
  ["Updates on your terms", "Ignore an update, let new versions wait some days, or let updates run only between the hours you choose.", "Settings"],
  ["Reports for clients, new from the ground up", "Your logo and colour, a summary in plain sentences, and a preview that shows the real pages.", "Reports"],
  ["Site tools for Classic Monks Pro", "Broken links, failed emails, scheduled tasks and code snippets from all your sites, in one place.", "Site tools"],
  ["Alerts in one list", "The bell at the top keeps what needs you until it is fixed. Each problem is told once with a desktop notice.", "Settings"],
  ["Alerts by email, Slack, Discord or Telegram", "Get the same alerts away from this computer. They leave from here, so only while it is on and WP Sites HQ runs.", "Settings"],
  ["Find out why a site won't connect", "Step by step, in the app, with a report you can copy. It has no passwords in it.", "Sites"],
  ["Starts with your computer, if you want", "Checks run in the background without a window. It is off until you turn it on.", "Settings"],
] as const;
export type NewsPage = (typeof NEWS)[number][2];

export function News({ onOpen }: { onOpen: (page: NewsPage) => void }) {
  return (
    <Page>
      <ol className="wn">
        {NEWS.map(([title, words, page]) => (
          <li key={title}>
            <h2>{title}</h2>
            <p>{words}</p>
            <Button small arrow aria-label={`Open ${page}: ${title}`} onClick={() => onOpen(page)}>
              Open {page}
            </Button>
          </li>
        ))}
      </ol>
    </Page>
  );
}
