---
id: "01M8HJAB27X0PZBF88XS4S35C1"
handle: E4.TS3
kind: tech
parent_id: "01M8HJAB27ZWDF6AJCA0QT3XCD"
status: draft
---

# E4.TS3 Spec health and trace recall

## E4.TS3.T1 Present scoped evidence metrics

**ID** `01M8HJAB2710GDGP24W2NW8D8D`

### E4.TS3.T1.AC1 Show reproducible health measurements

**ID** `01M8HJAB27WX6505DW376FBG1Z`

Coverage, churn and bugs appear where observed, along with recall, blast radius or duplication where measured. A metric identifies its source, scope, commit, time range and denominator. An authorized reader can follow it to source evidence.

### E4.TS3.T1.AC2 Label missing or disconnected measurements

**ID** `01M8HJAB27G7KXTDGTME7JHX17`

Unavailable denominators are visible. A disconnected viewer labels cached results with their last confirmed commit and time and separates them from live merge-gate state.

## E4.TS3.T2 Measure trace recall on Monst

**ID** `01M8HJAB27P38YZ65PW5VNTPXP`

### E4.TS3.T2.AC1 Capture the M4 gate evidence

**ID** `01M8HJAB272F5PTNV2MD57KPJ3`

Against Monst's own repository, the recorded evidence shows trace recall strictly above 90%. Record the checkout revision, run IDs, criterion scope, numerator, denominator and reproducible measure. A missing or empty coverage denominator cannot satisfy the gate.
