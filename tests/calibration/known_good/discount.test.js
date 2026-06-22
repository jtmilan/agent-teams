// known_GOOD test — meaningful assertions on values and edge cases.
// Covers the function with real expected-value checks (not bare invocation) and
// validates the error contract — the assertion density the reviewer wants.

const { finalPrice } = require("./discount");

test("applies a percentage discount", () => {
  expect(finalPrice(100, 10)).toBeCloseTo(90);
  expect(finalPrice(50, 50)).toBeCloseTo(25);
});

test("0% leaves price unchanged, 100% zeroes it", () => {
  expect(finalPrice(80, 0)).toBeCloseTo(80);
  expect(finalPrice(80, 100)).toBeCloseTo(0);
});

test("rejects out-of-range and invalid inputs", () => {
  expect(() => finalPrice(-1, 10)).toThrow(RangeError);
  expect(() => finalPrice(100, 150)).toThrow(RangeError);
  expect(() => finalPrice(100, -5)).toThrow(RangeError);
  expect(() => finalPrice(NaN, 10)).toThrow(RangeError);
});
