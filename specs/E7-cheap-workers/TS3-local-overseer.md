---
id: "01M8HJAB273R22G9BWAPFE1DQD"
handle: E7.TS3
kind: tech
parent_id: "01M8HJAB27ZF6YJDCNFE6THAXS"
status: draft
---

# E7.TS3 ONNX overseer and human overrides

## E7.TS3.T1 Evaluate a local classifier with labeled disputes

**ID** `01M8HJAB27A00BHZ55JN7TZ4YX`

### E7.TS3.T1.AC1 Classify with local, allowed inputs

**ID** `01M8HJAB27D0360Z6QTESFATPP`

The local ONNX overseer uses redacted observations and approved criterion context. Inference records classifier version and disposition. An unavailable or unsuitable result follows the existing rules or human escalation route.

### E7.TS3.T1.AC2 Use human decisions to guide retraining

**ID** `01M8HJAB2735GAVVJRT9MN4AYW`

Evaluation starts from a strong-model golden set and weights human overrides more highly. Reports expose override counts and rate by project and version so a project above the target can decide when to retrain.

## E7.TS3.T2 Reduce worker cost and keep override rate below 10%

**ID** `01M8HJAB279AD1KNPYR1SXWQ9A`

### E7.TS3.T2.AC1 Capture the M7 gate evidence

**ID** `01M8HJAB27Y5JHHV5S5YC92R00`

A recorded, comparable cohort shows an overseer override rate strictly below 10% and reduced worker spend per verified criterion relative to the prior worker baseline. Record cohort, classifier and routing versions, costs, verified count, number of evaluated decisions and number of human overrides. Report missing evidence as unavailable.
