import { describe, expect, it } from "vitest";
import { claimAmount, penaltyAmount, penaltyBps, poolShare } from "../packages/shared/src/cohort-math.js";

const DAY = 86_400n;
const SOL = 1_000_000_000n;

describe("penalty", () => {
  const start = 0n;
  const hard = 90n * DAY;

  it("is 25% on day one of a 90-day lock", () => {
    expect(penaltyBps(start, hard, 0n)).toBe(2_500n);
  });
  it("is 10% at the hard date", () => {
    expect(penaltyBps(start, hard, hard)).toBe(1_000n);
  });
  it("clamps after the hard date", () => {
    expect(penaltyBps(start, hard, hard + DAY)).toBe(1_000n);
  });
  it("README row A: break on day 9 of 90 with 10 SOL -> 2.35 SOL penalty", () => {
    expect(penaltyAmount(10n * SOL, start, hard, 9n * DAY)).toBe(2_350_000_000n);
  });
  it("README row B: break on day 45 of 90 with 10 SOL -> 1.75 SOL penalty", () => {
    expect(penaltyAmount(10n * SOL, start, hard, 45n * DAY)).toBe(1_750_000_000n);
  });
});

describe("pool split", () => {
  const pool = 2_350_000_000n + 1_750_000_000n; // 4.10 SOL
  const holding = 30n * SOL; // C 20 + D 10

  it("README row C: 20 SOL holder gets 2.73 SOL", () => {
    expect(poolShare(pool, 20n * SOL, holding)).toBe(2_733_333_333n);
    expect(claimAmount(20n * SOL, { poolAtReach: pool, holdingAtReach: holding })).toBe(22_733_333_333n);
  });
  it("README row D: 10 SOL holder gets 1.37 SOL", () => {
    expect(poolShare(pool, 10n * SOL, holding)).toBe(1_366_666_666n);
  });
  it("never pays out more than the pool", () => {
    const c = poolShare(pool, 20n * SOL, holding);
    const d = poolShare(pool, 10n * SOL, holding);
    expect(c + d).toBeLessThanOrEqual(pool);
  });
  it("empty holding pays nothing", () => {
    expect(poolShare(pool, 1n, 0n)).toBe(0n);
  });
});
