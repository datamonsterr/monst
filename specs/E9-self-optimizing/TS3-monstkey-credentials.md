---
id: "01M8HJAB279VH2K06Z8Y2H6C94"
handle: E9.TS3
kind: tech
parent_id: "01M8HJAB27TF8R2PZR12WEQKZX"
status: draft
---

# E9.TS3 MonstKey credentials, permissions, and audit

## E9.TS3.T1 Broker scoped worker credentials

**ID** `01M8HJAB2731GR1KVH64J8TAP2`

### E9.TS3.T1.AC1 Expose secret metadata and scoped leases

**ID** `01M8HJAB278HSS3VX2TVZXY7AJ`

An authorized manager configures a write-only encrypted vault input or supported provider reference. The client displays alias, scope, expiry and status. An eligible worker operation receives a short-lived lease scoped to its project or session without exposing raw secret material in model context, logs or UI.

### E9.TS3.T1.AC2 Rotate and revoke live access

**ID** `01M8HJAB27YCM273MQVPV5GV6V`

An authorized manager can test scope, rotate a reference and revoke an eligible lease. Expiry, denial, vault lock or provider failure is reported without secret values, and requests reconcile with the live service after disconnect.

## E9.TS3.T2 Enforce permission profiles and audit decisions

**ID** `01M8HJAB27BA6MDE2WJGWKPCJY`

### E9.TS3.T2.AC1 Bind human approval to a specific run and operation

**ID** `01M8HJAB27FBZC7WXX99NX7QGC`

A profile records harness, project scope, credential TTL, permitted egress and command approval policy. A destructive request is presented to an authorized human with its specific operation and live run, and the service revalidates scope before acting.

### E9.TS3.T2.AC2 Expose an authorized redacted audit log

**ID** `01M8HJAB278XVSR8KQXTETY5E3`

Audit records identify actor, time, target, action, relevant session and outcome for secret reads and permission decisions. Eligible readers can filter records and export only when policy allows.
