---
id: "01M8HJAB275S82V6ZDW8TBPD3C"
handle: E11.TS1
kind: tech
parent_id: "01M8HJAB2715V15QM45WBAC3Z8"
status: draft
---

# E11.TS1 Typed infrastructure and stress evidence

## E11.TS1.T1 Render a requirement-linked topology

**ID** `01M8HJAB27C8S732CJ03V7JPFW`

### E11.TS1.T1.AC1 Compile and inspect typed resource relationships

**ID** `01M8HJAB270RVS7N6K8QM0PXGY`

Given authorized typed configuration for an environment, the compiler produces an OpenTofu plan input and the topology exposes resources, directed dependency edges and linked NFRs with stable spec IDs. The accessible resource list exposes the same relationships as the canvas.

### E11.TS1.T1.AC2 Project stress results onto the topology

**ID** `01M8HJAB27P09F4SF72EN1SJQX`

An eligible k6 run records environment, time window, sample volume, observed latency, throughput, error or cost values, and comparison to linked NFR thresholds. Unspecified thresholds and missing evidence are visible. The reader can follow a failed observation to its NFR and run.
