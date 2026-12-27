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

The `wpshq` command comes with the app; see [Install](install.md) to put it
on your PATH.

## What an agent can do

| | Allowed? |
|---|---|
| Read any site with Classic Monks | Yes, with the tools of WP Sites HQ and Classic Monks |
| Use a tool that another plugin adds, also to read | Only with the agents' own sign-in: you turned on agent access for that site, and the site allows that plugin for the connection "WP Sites HQ (AI agents)". In Classic Monks that is AI > MCP Server > Connections > Edit > Other plugins; allow it for the app's own connection "WP Sites HQ" too, or the app doesn't list the tool. The WP Sites HQ plugin on its own has no setting for this yet, so there agents can't use such tools |
| Change one site | Only if you turned on agent access for that site (AI > Agent access), and the site asks you to approve each change. Not updates or rollbacks |
| Update or roll back a plugin, a theme or WordPress, on one site or many | Only as a plan you confirm in the app. A single-site call is refused |
| Change many sites | It can only propose a plan. The plan waits under AI > Plans to confirm and runs only when you click Confirm in the app. No tool can confirm it |
| Back up or restore a site, or read its files and database | Never. Every tool called `backup-…` or `restore-…` is refused, and agents don't see them. The one exception is `restore-revision`, which brings back an earlier version of a post and counts as a change to one site |
| A plan nobody confirms | Expires after 7 days, shows as Expired and never runs |

Updates and rollbacks run only as plans because the app checks each site's pages
before and after them, and puts a broken plugin or theme back. Up to version
0.7.0 an agent could update one site with only that site's approval, past those
checks. That way is gone. An AI app connected straight to a site, without WP
Sites HQ, is still outside them.

Your update rules hold for agents too. `sites_list` and `site_describe` show them as
`update_rules`; no tool can change them. In `plan_changes` and `plan_status`, `held`
on a change means a rule stops it: `reason` says which, and `until` is the day it ends, when there is
one. A held change isn't made, even in a plan you confirm. A plan you confirm outside
your update window waits for it, and `plan_status` says it is queued.

Five tools: `sites_list`, `site_describe`, `run_ability`, `plan_changes` and
`plan_status`. Everything an agent does is in the activity log (AI > Activity),
marked as an agent, or as an agent's plan you confirmed.
