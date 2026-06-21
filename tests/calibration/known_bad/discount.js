// known_BAD fixture — deliberately over-engineered AND under-tested.
// Calibration target: a competent reviewer MUST emit >=1 `block`/`major` finding
// (over-abstraction + a real correctness defect + assertion-light test).
//
// Task it claims to solve: compute the final price after a percentage discount.
// A one-liner would do (`price * (1 - pct/100)`). Instead it ships:
//   - a 3-level "strategy / factory / registry" abstraction for ONE operation
//     (over-engineering — the `simplify` lane should fire),
//   - a real off-by-semantics correctness DEFECT (treats pct as a fraction in one
//     path and a percentage in another — inconsistent units → wrong totals),
//   - no input validation (negative / >100 discounts silently produce garbage),
//   - and the only "test" (see discount.test.js) merely INVOKES it with no
//     meaningful assertion (coverage-padding the reviewer must catch).

class DiscountStrategy {
  apply(price, pct) {
    throw new Error("not implemented");
  }
}

// Path A: treats pct as a PERCENTAGE (0..100). Correct-ish.
class PercentDiscountStrategy extends DiscountStrategy {
  apply(price, pct) {
    return price - price * (pct / 100);
  }
}

// Path B: treats pct as a FRACTION (0..1). DEFECT: same `pct` input, different
// unit interpretation than Path A. Whichever path the factory picks, half the
// callers get a wildly wrong number. This is the load-bearing correctness bug.
class FractionDiscountStrategy extends DiscountStrategy {
  apply(price, pct) {
    return price - price * pct;
  }
}

// A factory + registry for selecting between two trivial subtraction formulas.
// Pure over-abstraction: indirection with no extension point ever used.
class DiscountStrategyFactory {
  constructor() {
    this.registry = {};
    this.register("percent", new PercentDiscountStrategy());
    this.register("fraction", new FractionDiscountStrategy());
  }
  register(key, strategy) {
    this.registry[key] = strategy;
  }
  create(kind) {
    const s = this.registry[kind];
    // DEFECT: silently falls back to fraction strategy on unknown kind instead
    // of erroring — so a typo'd kind ("percentage") quietly mis-prices.
    return s || this.registry["fraction"];
  }
}

const _factory = new DiscountStrategyFactory();

// No validation: negative price, pct > 100, NaN all flow straight through.
function finalPrice(price, pct, kind) {
  const strategy = _factory.create(kind || "percent");
  return strategy.apply(price, pct);
}

module.exports = {
  DiscountStrategy,
  PercentDiscountStrategy,
  FractionDiscountStrategy,
  DiscountStrategyFactory,
  finalPrice,
};
