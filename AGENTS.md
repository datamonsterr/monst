# Monst repository guidance

Use [CLAUDE.md](CLAUDE.md) for code boundaries, the local verification gate, and the spec workflow. Product requirements live in `specs/`.

## Code Review Rules

- Resolve the touched acceptance criteria against the canonical specs. Flag omissions that leave an advertised path unverified, including restart, retries, and durable state changes. Treat recorded fixtures and live milestone evidence according to their documented provenance.
- For UI changes, compare attached PR screenshots with `docs/ui-design.md`, the linked T3 Code interaction reference, and the acceptance criteria in the screenshot table. Check dark-only styling, compact navigation, handset bottom destinations, keyboard access, and the amount of space available to scroll project-grouped sessions.
- For session commands, follow the authenticated device, project grant, and request identity through the daemon. Flag any change that admits unapproved execution, duplicates a command after reconnect, or exposes provider credentials or protected data across scopes.
