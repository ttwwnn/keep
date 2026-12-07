import { describe, expect, it } from "vitest";
import { clockText, untilNextMinute } from "./ui/Battery";

describe("the time beside the battery", () => {
  it("is written as the Mac writes it: HH:mm, on the 24-hour clock", () => {
    expect(clockText(new Date(2026, 11, 7, 9, 5, 59))).toBe("09:05");
    expect(clockText(new Date(2026, 11, 7, 0, 0))).toBe("00:00");
    expect(clockText(new Date(2026, 11, 7, 23, 59))).toBe("23:59");
    expect(clockText(new Date(2026, 11, 7, 13, 40))).toBe("13:40");
  });

  it("turns when the minute does", () => {
    expect(untilNextMinute(new Date(2026, 11, 7, 9, 5, 0, 0))).toBe(60_000);
    expect(untilNextMinute(new Date(2026, 11, 7, 9, 5, 59, 900))).toBe(100);
    expect(untilNextMinute(new Date(2026, 11, 7, 9, 5, 30, 250))).toBe(29_750);
  });
});
