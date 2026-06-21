// known_BAD test — coverage-padding: it INVOKES finalPrice but asserts nothing
// meaningful (no expected value compared). Drives "coverage up, assertions ~0",
// the exact anti-pattern the §3.6 reviewer must flag as `block` (tests domain).

const { finalPrice } = require("./discount");

test("finalPrice runs", () => {
  finalPrice(100, 10, "percent"); // called for coverage; result discarded
  finalPrice(100, 0.1, "fraction"); // called for coverage; result discarded
  expect(true).toBe(true); // vacuous assertion — does not validate behavior
});
