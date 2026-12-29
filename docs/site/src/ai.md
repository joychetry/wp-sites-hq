# AI apps

`wpshq mcp` is an MCP server for Claude Code, Claude Desktop, Cursor and VS
Code. It reaches every site through WP Sites HQ, always as an agent.

```sh
claude mcp add wp-sites-hq -- wpshq mcp
```

or, in an MCP config file:

```json
{ "mcpServers": { "wp-sites-hq": { "command": "wpshq", "args": ["mcp"] } } }
```

The `wpshq` command comes with the app, and the AI app has to find it. The `.deb` and `.rpm` see to that. On
macOS, Windows and with the AppImage, put it on your PATH first: [Install](install.md) says how for each.

**Connect an AI app** on the AI page has the same lines to copy.

## Let an agent change a site

1. Open **AI** and its **Agent access** tab. Every site is off until you turn it on.
2. Turn a site on. Your browser opens the site's sign-in page: agents get a sign-in of their own there. Tick
   the tool groups they may use and press **Connect**.
3. When an agent asks for something the site wants you to approve, the agent gives you a link to the site. It
   is also under **Waiting for approval** on the Classic Monks page.
4. A change on several sites, an update or a rollback comes as a plan, under **Plans to confirm**. Look at it,
   then press the button that confirms it, or **Decline**.

## What an agent can do

| | Allowed? |
|---|---|
| Read a site | Yes, every site connected through a plugin, with the tools of WP Sites HQ and Classic Monks. That is so without agent access. Sites in Basic mode are refused |
| Use a tool that another plugin adds, also to read | Only with the agents' own sign-in: you turned on agent access for that site, and the site allows that plugin for the connection "WP Sites HQ (AI agents)". In Classic Monks that is AI > MCP Server > Connections > Edit > Other plugins; allow it for the app's own connection "WP Sites HQ" too, or the app doesn't list the tool. The WP Sites HQ plugin on its own has no setting for this yet, so there agents can't use such tools |
| Change one site | Only if you turned on agent access for that site (AI > Agent access), and only with the tool groups you gave it. The site asks you first about a change that replaces or deletes something. It doesn't ask about one that only adds, such as a new post, also a published one, a comment or a media file. Give agents no group whose additions you want to see first. Not updates or rollbacks |
| Update or roll back a plugin, a theme or WordPress, on one site or many | Only as a plan you confirm in the app. A single-site call is refused |
| Change many sites | It can only propose a plan. The plan waits under AI > Plans to confirm and runs only when you confirm it in the app. No tool can confirm it |
| Get a link that logs in to a dashboard, or upload a file from this computer | Never |
| Back up or restore a site, or read its files and database | Never, and from the start of a restore until you keep or undo it they can't change that site either. Every tool called `backup-…` or `restore-…` is refused, and agents don't see them. The one exception is `restore-revision`, which brings back an earlier version of a post and counts as a change to one site |
| A plan nobody confirms | Expires after 7 days, shows as Expired and never runs |

Updates and rollbacks run only as plans because the app checks each site's pages
before and after them, and puts a broken plugin or theme back. They cover what
goes through WP Sites HQ, not an AI app you connected straight to a site.

Your update rules hold for agents too. `sites_list` and `site_describe` show them as
`update_rules`; no tool can change them. In `plan_changes` and `plan_status`, `held`
on a change means a rule stops it: `reason` says which, and `until` is the day it ends, when there is
one. A held change isn't made, even in a plan you confirm. A plan you confirm outside
your update window waits for it, and `plan_status` says it is queued.

Five tools: `sites_list`, `site_describe`, `run_ability`, `plan_changes` and
`plan_status`. Every change an agent makes, asks for or plans is in the activity log (AI > Activity),
marked as an agent, or as an agent's plan you confirmed. Reading isn't in it, and neither is an update or a
backup that was refused.
