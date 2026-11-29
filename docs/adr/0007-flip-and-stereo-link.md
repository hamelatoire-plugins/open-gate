---
status: accepted (built)
---

# Flip mirrors the gain, and stereo link blends the levels

**Flip** turns the gate into a ducker. The gain is mirrored within the range (`range − gain`), so the signal drops by the range while the key is above the threshold and passes while it's below. Applying it after attack, hold and release keeps those controls meaning the same thing: Attack is still how fast it reacts when the key gets loud. With an external key this is the classic "duck the pad under the kick".

**Stereo Link** (0 to 100%) blends each channel's key level towards the louder channel's before the gain computer. At 100% both channels open and close together, so the stereo image doesn't shift. At 0% each channel gates on its own, for unrelated material on the two sides.

## Considered Options

- **A link on/off switch:** simpler, but a partial link is useful for wide sources where one side should still lead.
- **Linking the gains instead of the levels:** would need the two channels' hysteresis states to agree. Linking the levels gets the same result at 100% with one state machine per channel.

## Consequences

- Each channel keeps its own detector, hysteresis state and hold, so at partial link the two sides can open at slightly different times.
