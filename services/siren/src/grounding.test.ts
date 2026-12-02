import { describe, expect, it } from "vitest";
import { groundMessage } from "./grounding.js";

const call = (data: unknown) => ({ endpoint: "/x", url: "https://x", fetchedAt: "now", data });

describe("grounding", () => {
  it("accepts figures that appear in the payload", () => {
    const r = groundMessage("You are down to $71.79 while BONK is up 12.4%.", [call({ price: 71.79, change: "12.4" })]);
    expect(r.ok).toBe(true);
  });
  it("rejects a number that appears nowhere", () => {
    const r = groundMessage("SOL is at $400 right now.", [call({ price: 71.79 })]);
    expect(r.ok).toBe(false);
    expect(r.unsupported).toEqual(["400"]);
  });
  it("accepts derived figures passed explicitly", () => {
    const r = groundMessage("That is a 31.2% drawdown.", [call({})], [31.2]);
    expect(r.ok).toBe(true);
  });
  it("handles thousands separators", () => {
    const r = groundMessage("Volume fell to $1,250,000.", [call({ volume: 1250000 })]);
    expect(r.ok).toBe(true);
  });
  it("rejects an empty draft", () => {
    expect(groundMessage("", [call({})]).ok).toBe(false);
  });
});
