---
id: "01M8HJAB27SS4KR37EG4KV0NPJ"
handle: E11.TS4
kind: tech
parent_id: "01M8HJAB2715V15QM45WBAC3Z8"
status: draft
---

# E11.TS4 Collaborative editing and sync

## E11.TS4.T1 Co-edit and reconcile across projects

**ID** `01M8HJAB275Z5CDCFY9CQHCEE9`

### E11.TS4.T1.AC1 Share permitted revisions with draft presence

**ID** `01M8HJAB27KDN8D7T5192WFZ01`

Authorized editors on different clients can co-edit a spec draft through Loro and see presence, local-save status and current revision. Shared artifacts retain ownership and access metadata. Review decisions bind a specific revision through the normal approval flow.

### E11.TS4.T1.AC2 Revalidate offline edits on reconnect

**ID** `01M8HJAB27C1B2806Y0SHCD69P`

Eligible offline edits remain queued locally while the daemon can continue permitted local work. On reconnect the service revalidates authorization, merges eligible edits and surfaces conflicts affecting approved revisions or revoked access. Cloud approvals and role changes require Cloud authority, and live execution requires the owning daemon.

## E11.TS4.T2 Share a spec graph across projects

**ID** `01M8HJAB27A5SZP6HAVC61NPDW`

### E11.TS4.T2.AC1 Capture the M11 gate evidence

**ID** `01M8HJAB275QF5FHYF1T2TKYTF`

Demonstrate that an organization shares a spec graph across projects under scoped membership. Capture a cross-project read or authorized edit, review attribution, and a reconciled offline edit or device reconnect. Demonstrate tenant isolation and the default local-only handling of source and hidden tests. Record project and revision identities in the gate evidence.
