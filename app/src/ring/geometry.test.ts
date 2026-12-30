import { expect, test } from "vitest";
import { mark, TAU } from "./geometry";

test("the mark shows the free share of the disk", () => {
  expect(mark(0.25)).toBe(0.25 * TAU);
});

test("the mark keeps both slices visible on a full and on an empty disk", () => {
  expect(mark(0)).toBe(0.02 * TAU);
  expect(mark(1)).toBe(0.98 * TAU);
});

test("the mark looks like the logo until the disk is known", () => {
  expect(mark(null) / TAU).toBeCloseTo(0.2, 1);
});
