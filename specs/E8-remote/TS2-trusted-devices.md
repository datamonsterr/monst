---
id: "01M8HJAB27VQV2QHG11G5N28HR"
handle: E8.TS2
kind: tech
parent_id: "01M8HJAB27W0D3G77V0AK4X31V"
status: draft
---

# E8.TS2 Pairing, device access, and revocation

## E8.TS2.T1 Enroll devices using expiring invitations

**ID** `01M8HJAB27WHW6CCPXW2Z9BWZ8`

### E8.TS2.T1.AC1 Confirm the device and daemon identities

**ID** `01M8HJAB27AEXPVF1XVXFS3S8Q`

A trusted client with pairing authority issues a single-use QR invitation with expiry. A second device scans it or uses an equivalent entry path, exchanges its Ed25519 device identity, and confirms the expected daemon. Expired, used or invalid invitations fail with suitable recovery.

### E8.TS2.T1.AC2 Manage and revoke paired access

**ID** `01M8HJAB27R2KWP9QWAB8T16F1`

An authorized administrator sees device label, last seen and status and can rename or revoke a selected device. Revocation rejects new or resumed access for that device and clears protected cached views when detected. Paired sessions still enforce action permissions.
