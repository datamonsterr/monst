# Monst Phase 2 skill sources

Claude discovers slash commands and their callable dependencies under `skills/`. OtherSkill routes task-matched skills from `../.otherskill/bank/`. Bank entries include their source URL and Git revision in `.otherskill.json`.

An existing global OtherSkill Claude `UserPromptSubmit` hook resolves `otherskill.config.json` from the prompt working directory. If your workstation has no global hook, install the launcher, supply an OpenRouter credential via `OPENROUTER_API_KEY` or OtherSkill’s private credential store, and run `otherskill setup --agent claude --scope project --portable --non-interactive` from the Monst root. The bank is project-only and the model chain uses free OpenRouter Decisions models.

## Native Claude skills

- pstack `0.9.159` came from `npx open-pstack --only claude` in an isolated installer environment. The project copies retain the MIT licenses and attribution notices. `/interrogate` uses `/arena` and `/in-your-own-words`. `/arena` reads the `poteto-mode` subagent guidance as reference material. The verification workflows retain their maintenance, formal verification and statechart dependencies. [pstack-claude revision](https://github.com/michael-denyer/pstack-claude/tree/3f92b292b1d57f4fc544dc304584dc6a48963453)
- Matt Pocock’s skills retain their MIT license. `/ubiquitous-language` comes from the final upstream revision containing it. [Current skill revision](https://github.com/mattpocock/skills/tree/bbadaa631c37af594e5a05c9cefacd9956136b18), [ubiquitous-language revision](https://github.com/mattpocock/skills/tree/f958fa17c1b62c3f7be38fc09512669acf6b64fc/skills/deprecated/ubiquitous-language)
- The companion came from the installed OtherSkill release. Its source revision did not include an explicit license. [OtherSkill revision](https://github.com/datamonsterr/other-skill/tree/979057174f84e0361f301717c87da3b6698ecedf/examples/polly/skills/use-otherskill)

| Source | Project files |
| --- | --- |
| pstack | [blast-radius](skills/blast-radius/SKILL.md), [create-verification-skill](skills/create-verification-skill/SKILL.md), [interrogate](skills/interrogate/SKILL.md) |
| pstack dependencies | [arena](skills/arena/SKILL.md), [in-your-own-words](skills/in-your-own-words/SKILL.md), [maintain-verification-skill](skills/maintain-verification-skill/SKILL.md), [poteto-mode reference](skills/poteto-mode/SKILL.md), [setup-pstack](skills/setup-pstack/SKILL.md), [create-formal-verification-skill](skills/create-formal-verification-skill/SKILL.md), [maintain-formal-verification-skill](skills/maintain-formal-verification-skill/SKILL.md), [statechart](skills/statechart/SKILL.md) |
| Matt Pocock | [grill-with-docs](skills/grill-with-docs/SKILL.md), [improve-codebase-architecture](skills/improve-codebase-architecture/SKILL.md), [tdd](skills/tdd/SKILL.md), [to-spec](skills/to-spec/SKILL.md), [to-tickets](skills/to-tickets/SKILL.md), [ubiquitous-language](skills/ubiquitous-language/SKILL.md) |
| Matt Pocock dependencies | [codebase-design](skills/codebase-design/SKILL.md), [code-review](skills/code-review/SKILL.md), [domain-modeling](skills/domain-modeling/SKILL.md), [grilling](skills/grilling/SKILL.md), [setup-matt-pocock-skills](skills/setup-matt-pocock-skills/SKILL.md) |
| OtherSkill | `use-otherskill` (local restore below) |

## OtherSkill bank

The pinned `rust-conventions` and `openrouter-models` sources did not include an explicit license. Their source URLs and revisions are recorded alongside the local copies. [rust-conventions source](https://github.com/flntfnd/ai-agent-skills/tree/b1decf284bfc90a3807cfd2fe959ea0436f819c5/skills/claude/rust-conventions), [openrouter-models source](https://github.com/OpenRouterTeam/skills/tree/a110aad6072364da5e8017efc7a7873262164b11/skills/openrouter-models)

| Category | Project files |
| --- | --- |
| Backend | [postgres-best-practices](../.otherskill/bank/backend/postgres-best-practices--6e3890ee8b8c84fc/SKILL.md), `rust-conventions` (local restore below), [rust-skills](../.otherskill/bank/backend/rust-skills--3bf374505c8bcd4f/SKILL.md) |
| DevOps | [docker-agent-config](../.otherskill/bank/devops/docker-agent-config--eef9084ba3109056/SKILL.md), [docker-agent-deploy](../.otherskill/bank/devops/docker-agent-deploy--2c29d3f00428351a/SKILL.md), [docker-agent-run](../.otherskill/bank/devops/docker-agent-run--250e4acf04d7fb15/SKILL.md), [docker-build-strategies](../.otherskill/bank/devops/docker-build-strategies--424416931cd72550/SKILL.md), [docker-compose-patterns](../.otherskill/bank/devops/docker-compose-patterns--ce8c8b1250d1d132/SKILL.md), [docker-destructive-guardrails](../.otherskill/bank/devops/docker-destructive-guardrails--11ca8238543f5d21/SKILL.md), [docker-docs](../.otherskill/bank/devops/docker-docs--4155bc98d5c5104e/SKILL.md), [docker-project-foundations](../.otherskill/bank/devops/docker-project-foundations--8ed8c94ddd9ef14f/SKILL.md), [docker-sandboxes-kits](../.otherskill/bank/devops/docker-sandboxes-kits--642d7c79d9783654/SKILL.md), [docker-sandboxes-lifecycle](../.otherskill/bank/devops/docker-sandboxes-lifecycle--b9ad0bac2a1ee0f4/SKILL.md), [docker-sandboxes-network-credentials](../.otherskill/bank/devops/docker-sandboxes-network-credentials--670612ae0c5a0aca/SKILL.md) |
| LLM | `openrouter-models` (local restore below) |
| Management | [git-guardrails-claude-code](../.otherskill/bank/management/git-guardrails-claude-code--9f675d7dd1ae478b/SKILL.md), [mcp-builder](../.otherskill/bank/management/mcp-builder--6c00df7a93332ff6/SKILL.md), [principle-encode-lessons-in-structure](../.otherskill/bank/management/principle-encode-lessons-in-structure--3afc69b2e17e0335/SKILL.md) |
| Testing | [playwright-cli](../.otherskill/bank/testing/playwright-cli--d5daf0da1da6e118/SKILL.md) |

## Restore workstation-local packs

These three packs are Git-ignored because their pinned sources have no explicit license. On a fresh workstation, run the following from the Monst root with OtherSkill installed and Git 2.49 or newer. The two bank restores keep their pinned checkouts in the user cache for repeatable imports.

```sh
(
  set -eu
  monst_skill_restore_dir="${XDG_CACHE_HOME:-$HOME/.cache}/monst/skill-sources"
  mkdir -p "$monst_skill_restore_dir"
  restore_source() {
    if [ -d "$3/.git" ]; then
      test "$(git -C "$3" rev-parse HEAD)" = "$1"
    else
      git clone --quiet --revision="$1" "$2" "$3"
    fi
  }
  restore_source 979057174f84e0361f301717c87da3b6698ecedf \
    https://github.com/datamonsterr/other-skill "$monst_skill_restore_dir/companion"
  mkdir -p .claude/skills/use-otherskill
  cp "$monst_skill_restore_dir/companion/examples/polly/skills/use-otherskill/SKILL.md" \
    .claude/skills/use-otherskill/SKILL.md
  restore_source b1decf284bfc90a3807cfd2fe959ea0436f819c5 \
    https://github.com/flntfnd/ai-agent-skills "$monst_skill_restore_dir/rust"
  otherskill add --scope project --category backend \
    "$monst_skill_restore_dir/rust/skills/claude/rust-conventions"
  restore_source a110aad6072364da5e8017efc7a7873262164b11 \
    https://github.com/OpenRouterTeam/skills "$monst_skill_restore_dir/routing"
  otherskill add --scope project --category llm \
    "$monst_skill_restore_dir/routing/skills/openrouter-models"
)
```
