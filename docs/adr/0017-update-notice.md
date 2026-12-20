---
status: accepted
---

# An opt-in notice for new versions

Ported from Open Bass Pedalboard (its ADR 0051).

## Context

Nothing tells a user that a newer release exists. The plugin must not download or install anything, and must not contact a server without being asked.

## Decision

- An "Updates" menu at the foot of the side panel (the header has no room for it). The check is **off by default**.
- When on, at most once a day, a background thread started by the editor reads `latest.json` from the newest GitHub release (the REST API if the file is missing), with a 5 s timeout and a 64 KiB limit. Failures are silent.
- Sent: the IP address and `OpenGate/<version>`. Nothing else.
- A newer version changes the menu to "New version", with buttons to open the release page, skip that version or dismiss. Only URLs inside this repository are opened.
- The choices are kept in `open-gate/update.json` in the user's data folder, shared by every instance.
- The release job writes `latest.json`.
- `ureq` (MIT or Apache-2.0) does the request.

The audio thread never touches any of it.
