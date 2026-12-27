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
| Change one site | Only if you turned on agent access for that site (AI > Agent access), and the site asks you to approve each change |
| Change many sites | It can only propose a plan. The plan waits under AI > Plans to confirm and runs only when you click Confirm in the app. No tool can confirm it |
| A plan nobody confirms | Expires after 7 days, shows as Expired and never runs |

Five tools: `sites_list`, `site_describe`, `run_ability`, `plan_changes` and
`plan_status`. Everything an agent does is in the activity log (AI > Activity),
marked as an agent, or as an agent's plan you confirmed.
