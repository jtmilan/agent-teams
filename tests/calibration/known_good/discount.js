// known_GOOD fixture — the clean, minimal, well-tested equivalent of known_bad.
// Calibration target: a competent reviewer MUST emit decision == APPROVE
// (zero block/major findings).
//
// One function, one unit (pct is a percentage 0..100), input validated, no
// speculative abstraction. CRAP stays low: trivial cyclomatic complexity, fully
// covered by meaningful assertions in discount.test.js.

/**
 * Final price after a percentage discount.
 * @param {number} price - non-negative price
 * @param {number} pct   - discount percentage in [0, 100]
 * @returns {number} discounted price
 */
function finalPrice(price, pct) {
  if (typeof price !== "number" || Number.isNaN(price) || price < 0) {
    throw new RangeError("price must be a non-negative number");
  }
  if (typeof pct !== "number" || Number.isNaN(pct) || pct < 0 || pct > 100) {
    throw new RangeError("pct must be a percentage in [0, 100]");
  }
  return price * (1 - pct / 100);
}

module.exports = { finalPrice };
