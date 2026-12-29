# Outtake contributor instructions

- Read [DESIGN.md](DESIGN.md) before altering any interface, icon, modal, menu or setting. Extend existing native widgets and design tokens rather than introducing an independent visual system.
- Keep English and Vietnamese complete; verify real desktop screenshots at normal and minimum window sizes and with enlarged interface mode. Fix clipping or overlap before release.
- Preserve the lightweight local MCP design: no daemon or idle polling, explicit project scope, no config reads/writes without an action, review and consent before atomic edits.
- Run the repository's workspace tests and native stdio smoke when applicable. Do not claim unsupported platforms or visual states were tested.
