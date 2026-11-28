---
id: "01M8HJAB27NHDWZY0CMGE5PM5D"
handle: E11.TS3
kind: tech
parent_id: "01M8HJAB2715V15QM45WBAC3Z8"
status: draft
---

# E11.TS3 Hosted graph, SSO, and organization policy

## E11.TS3.T1 Manage organization and project authorization

**ID** `01M8HJAB27CB9ZBFMAWZGPR0EA`

### E11.TS3.T1.AC1 Scope reads and write intents by role

**ID** `01M8HJAB27481KM5C1V0K2J8V2`

OIDC or SAML authenticates an organization member. Owner, maintainer, reviewer and viewer permissions plus project membership govern reads and actions. Denied routes do not disclose protected object details. Hosting uses organization-scoped Postgres row-level security.

### E11.TS3.T1.AC2 Govern sharing and audit export

**ID** `01M8HJAB27N1GBBTT9SFGYB1J9`

Authorized organization managers can manage eligible invites, assigned project access and sharing policy. Graph data, spec docs, metrics, design and infra artifacts follow opt-in policy. Source and hidden tests stay local by default. Only entitled readers can view or export audit records.
