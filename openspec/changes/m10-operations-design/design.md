## Context

Design partners need to see why a spec is blocked, expensive or visually off target. M10 connects operational and design evidence to the same approved criteria. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M10 delivers operations and design. The canonical technical specs [E10.TS1](../../../specs/E10-operations-design/TS1-monstey-operations.md), [E10.TS2](../../../specs/E10-operations-design/TS2-monstra-portfolio.md), [E10.TS3](../../../specs/E10-operations-design/TS3-monstdesign-artifacts.md) define the behavior and acceptance criteria.

## Decisions

- Ingest CI, cost and alert provider records independently and preserve attribution, source and last observed time. Expose unknown attribution and estimates explicitly in typed responses.
- Build portfolio rows from the permitted project and milestone view. Use stable criterion links in outbound GitHub Issues or Linear sync and retain the external identifier and result for later updates.
- Store design artifacts, annotations and approved reference revisions against stable criteria. Isolate artifact rendering from privileged daemon and shell commands and keep a text anchor for each pin.
- Bind visual comparisons to the reference, viewport, commit and criterion revision. Send linked verification evidence through the existing MonstLoop flow.

## Risks and trade-offs

A stale provider row or screenshot could look current. Show its provenance and capture time and require live service authority for acknowledgements, sync changes and review submissions.

## Migration plan

Connect permitted test integrations and compare provider and artifact evidence with source records. Onboard design partners with named projects and record recurring use for the gate.

## Open questions

- Agree on design-partner cohort and observation duration before evaluating weekly use.
