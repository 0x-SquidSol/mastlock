import { describe, expect, it } from "vitest";
import { observationHash, targetHeld, type Observation } from "./index.js";

const obs = (priceUsd: number, i: number): Observation => ({ fetchedAt: `t${i}`, url: "u", priceUsd });

describe("targetHeld", () => {
  const target = 400_000_000n; // $400

  it("needs N consecutive observations at or above target", () => {
    const w = [obs(399, 0), obs(401, 1), obs(402, 2)];
    expect(targetHeld(w, target, 3)).toBe(false);
    expect(targetHeld([...w, obs(400, 3)], target, 3)).toBe(true);
  });
  it("a single wick does not trigger", () => {
    expect(targetHeld([obs(410, 0)], target, 3)).toBe(false);
  });
  it("a dip inside the tail resets", () => {
    expect(targetHeld([obs(405, 0), obs(399.99, 1), obs(405, 2)], target, 3)).toBe(false);
  });
});

describe("observationHash", () => {
  it("is deterministic and sensitive to the window", () => {
    const a = observationHash([obs(1, 0), obs(2, 1)]);
    const b = observationHash([obs(1, 0), obs(2, 1)]);
    const c = observationHash([obs(1, 0), obs(3, 1)]);
    expect(Buffer.from(a).equals(Buffer.from(b))).toBe(true);
    expect(Buffer.from(a).equals(Buffer.from(c))).toBe(false);
    expect(a.length).toBe(32);
  });
});
