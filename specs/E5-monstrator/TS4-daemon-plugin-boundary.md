---
id: "01M8HJAB277GG286Q6VHSNXR4Q"
handle: E5.TS4
kind: tech
parent_id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
status: draft
---

# E5.TS4 Daemon events and plugin boundary

## E5.TS4.T1 Serve consistent session events

**ID** `01M8HJAB277M02RCZ7CGRZQSXE`

### E5.TS4.T1.AC1 Share typed command and event contracts

**ID** `01M8HJAB27VCAXGB0MNJDKPAF5`

The CLI and browser use the daemon's typed HTTP commands and WebSocket events for the same authorized session. Event gaps recover from an authoritative snapshot. The API uses bounded delivery and exposes cancellation outcomes.

### E5.TS4.T1.AC2 Deliver attributable events to extensions

**ID** `01M8HJAB270NZMGY8EXS4QYP0Z`

A typed session or evidence event carries stable subject identity, timestamp and provenance so a listener can link it to the run and spec. A consumer restricted to another project receives only its permitted projection.

## E5.TS4.T2 Define the extension host boundary

**ID** `01M8HJAB27S9FMYAWQND8TE8ZS`

### E5.TS4.T2.AC1 Register modules through a common contract

**ID** `01M8HJAB27FBZZ3MMQN6SXEGBT`

Built-in modules and eligible WASI components or JSON-RPC process plugins register through the same versioned host contract. Tests exercise registration and a representative scoped event for each supported plugin transport.

### E5.TS4.T2.AC2 Isolate plugin lifecycle and capabilities

**ID** `01M8HJAB27G13664P07NMNEN4F`

A plugin gets the scoped operations and event projections it declares and the host permits. An incompatible version, failed subprocess, or rejected capability is attributable to that plugin. Daemon sessions remain available when an extension fails.
